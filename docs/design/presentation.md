# Design — Fenêtre, entrées et présentation des images (`presentation`)

| | |
|---|---|
| **Chantier** | P2 |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-27 |
| **Specs d'entrée** | `docs/specs/presentation-et-latence.md` (lue en entier, §1 à §16, le 2026-11-27) ; ce que `docs/specs/rhi.md` dit de la présentation (§5, §6 « Vulkan : présentation », « Acquisition du drawable Metal », CL-4, CL-5, Q-6, P-12) ; l'étude verrouillée `docs/references/etude-affichage-latence.md` (lue en entier) et sa ligne de `docs/references/etat-de-l-art.md` (§2.6) ; pour ce qu'elles demandent ici : `etude-code-de-jeu.md` §4.3 et §9.1, `etude-interface-jeu.md` §6, `etude-editeur.md` (T-EDI-6), `etude-usages-hors-jeu.md` (T-XR-1, T-XR-2) |
| **Crates concernées** | `t3dd_platform` (module `window` : les fenêtres, les écrans, la boucle des événements du système), `t3dd_input` (module `input` : les appareils, l'échantillonnage au plus tard, la carte d'entrées), `t3dd_present` (module `present` : le rythme, les images en vol, le limiteur, la présentation, les marqueurs de latence) ; demandées par ce design, toutes en couche 2 : `t3dd_vendor_latency` (module `vendor_latency`, les outils de faible latence des fabricants par le pilote), `t3dd_xr` (module `xr`) ; quatre crates-frontière (§10) : `t3dd_win32_bridge`, `t3dd_apple_bridge`, `t3dd_android_bridge`, `t3dd_openxr_bridge` |
| **Designs dont celui-ci dépend** | `gpu.md` (`VALIDÉ`, DEC-241, avec son amendement 1 du 2026-11-27, tel qu'il est sur `develop` au commit `46184216` : §3.19, §3.20, §3.21, §3.23, §4, §9, §10 (marques P171 à P179), §13.6, §14, §15 relus ; ses lignes 10 à 18 acceptent les neuf premières demandes de ce design, sa ligne 19 rend la dixième au mainteneur ; son **amendement 2**, commit `0aac3b89`, relu pour ce qui touche ce design : la vue fille sous AppKit, `gpu.device.close_wait_ms`, la demande d'image après une ressource rendue prête, le refus de tvOS et de visionOS, ses questions 10 à 12 ; son **amendement 3**, commit `6ccc01ea`, DEC-247 : le `DisplayLinkControl`, la destruction de la surface sur le fil principal, `request_all()` ; son **amendement 4**, commit `5ea76bcc`, DEC-248 : le réveil du fil de présentation par le lien (`DisplayLinkSink`, `link_update`, `LinkUpdate`) et le refus d'une heure visée tant qu'un lien sert la surface, `gpu.surface.target_time_with_link` ; son **amendement 5**, commit `855d2222`, DEC-249 : le cœur de l'appareil possédé avec ses surfaces (P194), les heures vraies d'affichage sous Metal par la garde des images présentées (P149, `gpu.metal.presented_times`, `gpu.timing.history_images`), `create_surface(target, desc)`, `gpu.stale_handle` et `gpu.surface.image_stale`, l'exclusion du lien et de la présentation à une heure, l'espace de couleur de la couche, la borne d'`acquire` sous Metal ; son §3.21 et DEC-241 pour la réouverture après une perte de la carte, `gpu.lost.policy = reopen` ; son **amendement 7**, commit `235df3ed`, et ses retouches, commits `15d7e818` et `e458f819` (DEC-251, DEC-252), relus tels qu'ils sont sur `develop` à `e458f819` (§3.3, §3.5, §3.6, §3.20 « la session d'un casque », §4, §10 : F21, F33, F34, P113, P196 à P207 ; §12, §13.1, §13.3, §13.6, §14, §15) : tvOS 18 et visionOS 2 au plancher, la session d'un casque dans ses frontières de Vulkan et de Direct3D 12 (F33), le casque d'Apple dans sa frontière Metal (F34), le verrou carte par carte, la reprise après `gpu.queue_busy` ; ce design s'y accorde par son amendement 2) ; `frame.md` amendement 13, point 91 (la demande d'image du système) et point 95 (f) (`LatePresentation` s'écrit en P2, avec `InputSinceBoundary`), et les lots `frame-accroche-entrees` et `frame-presentation-tardive` de `docs/plan/P2-lots.md` ; `frame.md`, `core.md`, `ordonnanceur.md`, `commandes.md`, `reglages.md` (tous `VALIDÉ`, pris tels quels ; ce que ce design leur demande est au §13.6) |
| **Relecture de conformité** | première relecture du 2026-11-27 : « non conforme » (3 bloquants, 20 majeurs, 19 mineurs) ; ce brouillon les traite tous, écart par écart (voir le compte rendu de l'architecte) ; seconde relecture du 2026-11-28 : « non conforme, près du but » (0 bloquant, 6 majeurs, 15 mineurs), tous traités ; troisième relecture du 2026-11-28 : « non conforme » (0 bloquant, 4 majeurs, 6 mineurs), tous traités, en accord avec l'amendement 4 de `gpu.md` ; quatrième relecture du 2026-11-28 : « non conforme » (0 bloquant, 3 majeurs, 4 mineurs, nés de la passe précédente), tous traités ; cinquième relecture du 2026-11-28 : « non conforme » (2 majeurs, 11 mineurs, dont un, m9, dans `gpu.md`), traités, sauf m9, une précision du nom d'un banc dans `gpu.md`, faite par l'agent qui conduit (`gpu.md` amendement 5, ligne 17) ; cette dernière passe (deux règles, onze retouches de texte) relue par l'agent qui conduit le chantier, comme le cinquième contrôle le prévoyait ; soumis au mainteneur le 2026-11-28 |

Ce que ce design change pour le mainteneur, en une phrase : c'est lui qui **ouvre la
fenêtre**, qui lit le clavier, la souris, la manette et le toucher **au dernier moment**,
et qui montre chaque image à l'écran **au bon moment** : la sensation qu'un jeu répond tout
de suite et qu'il défile sans à-coups vient d'ici.

## 1. Objectifs et non-objectifs

**Ce que ce système fait dans P2.**

1. **Les fenêtres et les écrans, sur toutes les plateformes à égalité** (DEC-148) : créer,
   montrer, cacher, réduire, agrandir, mettre au premier plan, redimensionner, passer en plein
   écran, fermer une fenêtre, chacun par une commande (§9) ; lire chaque écran
   (taille, échelle, cadence exacte, plage de cadence variable, capacité HDR) et suivre ses
   changements à chaud (EX-13) ; survivre à la mise en veille, à la perte et au retour de la
   surface (Android, iOS) ; plusieurs fenêtres, chacune avec son rythme (T-EDI-6).
2. **Les entrées, lues au plus tard, datées, dans l'ordre, sans allocation par
   événement** : clavier, souris (brute, sans accélération ni lissage), molette, manettes,
   toucher, stylet, texte et méthode de saisie ; branchement et retrait à chaud ; chaque
   événement garde son heure (celle du système quand elle existe, sinon celle de sa
   réception, et l'événement dit laquelle) ; échantillonnage **à la frontière de chaque pas**
   (la simulation) et **au début de chaque image** (l'affichage), par le même chemin pour tous
   les genres d'entrée, chacun avec sa borne d'âge écrite depuis l'arrivée (EX-11, §3.10) ; **un
   genre d'entrée, un seul producteur** (un appui, un front) ; toute entrée devient une commande enregistrée et rejouable
   (règle n°3, DEC-132), et toute entrée s'injecte par le même chemin que l'entrée réelle.
3. **La carte d'entrées** (T-JEU-11, part de P2), une forme à nous (§3.10) : une table de
   **lignes** qui change un geste d'un élément du matériel **directement en une commande de jeu
   déjà déclarée** (DEC-132), sans objet « action » entre les deux ; des **profils de source**
   par joueur (zone morte, sensibilité, courbe, inversion), appliqués une fois par élément ; des
   **situations** par joueur (des drapeaux, pas un empilement) qui choisissent les lignes ;
   rechargeable à chaud ; remappage par le joueur **par commandes** (`input.row.*`), écrit dans
   sa portée `user`.
4. **Le rythme des images** : un pilote de rythme à nous, fondé sur l'**heure réelle
   d'affichage** que donne chaque plateforme (T-LAT-8, R1) ; l'attente du système avant de
   lire l'entrée (T-LAT-9) ; une ou deux images en vol, choisies à chaud par la mesure
   (T-LAT-2) ; le limiteur d'images par seconde précis et sans valeur magique (T-LAT-4) ; la
   fréquence variable avec un plafond calculé (T-LAT-11) ; le démarrage tardif d'une image
   (Q-5) ; ce que voit le joueur quand une image manque.
5. **La présentation** : le fil qui acquiert et présente, le mode choisi par capacité
   (T-LAT-1 amendé : FIFO piloté à l'heure par défaut, MAILBOX en repli visible), l'accord
   avec les chemins `compose`, `copy` et `direct` de `gpu.md` §3.20, toutes les attentes
   bornées (EX-5), toute image perdue comptée (EX-15), les profils de sortie HDR lus à chaud
   (T-LAT-12, part de P2).
6. **La caméra lue au dernier instant** (T-LAT-3) : au début de l'image (présentation tardive
   de `frame.md` §3.12), puis juste avant la soumission, puis — là où la règle de l'API le
   permet, vérifiée par son lot — à l'exécution par la carte graphique ; la reprojection de
   rotation, écrite et éteinte (T-LAT-14).
7. **La latence mesurée sur tous les chemins** (T-LAT-16) : des marqueurs par image, de
   l'entrée datée à l'heure d'affichage rapportée, posés toujours ; le **protocole du banc
   `bench/latence`** (C-7, DEC-157) ; l'erreur d'animation (C-6) ; une seule interface de
   « mode basse latence » (T-LAT-13), dont notre pilote de rythme est le chemin présent
   partout, et les outils des fabricants par le pilote (T-LAT-5, DEC-156).
8. **Le module `xr`** demandé par `gpu.md` §13.6 (T-XR-1, T-XR-2) : son contrat, ses chemins,
   bloqués et visibles sans casque (DEC-142).
9. **Le premier résultat visible du chantier** : `examples/p2-fenetre`, **une fenêtre qui
   montre une image**, pilotable par commandes et lançable sans fenêtre (§14), livré en trois
   lots nommés (`exemple-L1` à `exemple-L3`, §14) jusqu'à ce que demande le brief de P2 : un
   rendu bindless minimal et une caméra relue au dernier instant.

**Ce qu'il ne fait pas, et où c'est traité.**

| Hors de ce design | Où |
|-------------------|----|
| L'objet natif d'affichage (couche Metal, chaîne d'images Vulkan, chaîne d'échange DXGI), l'acquisition et la présentation natives, les horodatages que rend l'API graphique, l'étalonnage des horloges GPU | `gpu.md` §3.20, §3.21 ; ce design en fixe la **politique** et en demande les compléments (§13.6, « Demandes à `gpu.md` ») |
| La passe finale de sortie elle-même (tonalité, gamut, fonction de transfert, interface au blanc de papier) : son shader | `shaders-et-pipelines.md` (P2) pour la compilation, `image-finale.md` (P3c) pour la tonalité ; ce design en écrit le **contrat** (§3.13) |
| Le graphe des passes, les coupures, l'enregistrement parallèle | `render-graph.md` (P2) |
| Les commandes de jeu elles-mêmes (sauter, viser) et leurs effets | les modules de jeu (P7, `mecaniques-de-jeu.md`) ; la carte d'entrées en livre le format et le chemin |
| L'éditeur de cartes d'entrées, les panneaux, le menu de remappage du joueur | P8, P3b (« Dans l'éditeur », §9) ; le menu de remappage n'appelle que les commandes `input.row.*` et `input.element.wait` de ce design |
| L'**écran de calibration du blanc de papier** (DEC-158, T-LAT-12) : la mire que le joueur règle | `interface-de-jeu.md` (P3b) : ce design en donne la valeur par défaut (celle du système, sinon 203 cd/m²) et le réglage `present.hdr.paper_white_nits` que l'écran écrit par `setting.user.set` ; la demande est portée au §13.6 |
| Le presse-papiers | `interface-de-jeu.md` (P3b), là où le texte s'édite : écart déclaré au §13.1 |
| La résolution dynamique (Q-6, EX-8) | `niveaux-de-rendu.md` et `upscaling.md` (P3) ; ce design en fournit les mesures (temps GPU, images manquées) et la règle de non-oscillation de son côté (§3.12) |
| La génération d'images | P3 (T-RND-11) ; ce design en tient les deux compteurs (T-LAT-15) et son point d'accroche dans le rythme (§3.12) |
| L'export web | `export-web.md` (P8b) ; table « Export web » au §8 |

**En quoi ce système fait mieux que le moteur étudié.** Il est le minimum (DEC-069). Ce
design ne dessine rien : il apporte à **C-10** (plus d'images par seconde) en ne prenant aucun
cœur de calcul pendant l'image (ses fils dorment, §3.6), en n'ajoutant aucune attente entre
la simulation, la préparation et la carte graphique (D3), et en laissant la carte graphique
travailler une image d'avance quand la mesure le demande (deux images en vol) ; à **C-11**
(une image plus belle), il n'enlève rien et ajoute la sortie HDR adaptée au pic réel de
l'écran (T-LAT-12) et une cadence qui suit l'écran au lieu de le supposer à 60 Hz.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Moins d'images de retard entre le geste et l'écran** : une image en vol par défaut quand le processeur et la carte graphique tiennent ensemble dans la période (deux sinon, choisi à chaud), attente du système **avant** la lecture de l'entrée, entrée lue à la frontière de chaque pas et relue au début de l'image, caméra relue juste avant la soumission. Le moteur étudié accumule une image de rendu, jusqu'à deux images de recouvrement et une file de trois images | LAT-F1, LAT-F2, LAT-F9, §6.2 de la spec | **C-7**, `bench/latence` (protocole au §12) : latence médiane et p99 de l'entrée datée à l'heure d'affichage rapportée, par mode ; seuil proposé au §12 |
| **Un même chemin et une borne écrite pour toutes les entrées**, sur toutes les plateformes : clavier, souris, manette et toucher passent par la même frontière ; sous Windows, une manette arrive par GameInput, chaque lecture datée par le système et lue à son arrivée, sans appui perdu au-delà de ce que l'appareil lui-même rapporte (un appui plus bref que l'intervalle de ses rapports n'existe pour personne) (DEC-268, amendement 12) ; là où GameInput manque, le repli (XInput lu juste avant chaque frontière et chaque départ, gilrs pour les autres) garde l'écart dit au §13.1 ; **pendant tout P2, et tant que les deux fichiers de GameInput ne sont ni livrés avec le jeu (question 9, export de P8) ni installés sur la machine, ce repli est vraisemblablement le cas général sous Windows** (le moteur d'exécution d'origine de Windows ne porte probablement pas l'API v4 : à relever, §13.1) ; le clavier n'a plus une à deux images de retard sur macOS et Linux | LAT-F3, CL-1, EX-11 | test `input_age_same_for_every_kind` (injection des quatre genres et d'une manette sans événement, cadences de pas et d'image différentes, âge relevé contre la borne de chaque chemin) ; `gameinput_age_is_that_of_a_key` (une source GameInput d'essai) ; B6 `bench/entree-haute-frequence` par genre et par plateforme |
| **Une cadence régulière, à la vraie fréquence de chaque écran** : cadence lue, suivie à chaud, plage de fréquence variable lue, plafond calculé sous le maximum, phase tenue sur l'heure d'affichage réelle et non sur un sommeil ; aucun écran supposé à 60 Hz | LAT-F5, LAT-F6, LAT-F14, CL-2, CL-4, CL-7 | **C-6**, `bench/pacing` : écart-type du temps d'image < 0,5 ms, 1 % les plus lents ≥ 90 % de la moyenne, erreur d'animation, avec et sans fréquence variable |
| **Aucune attente sans délai, aucune image perdue sans le dire** : chaque attente (acquisition, présentation, signal de l'écran) a sa borne et son compte ; une image non montrée est comptée, avec sa raison | LAT-F7, LAT-F16, CL-5, CL-15, EX-5, EX-15 | tests `every_present_wait_is_bounded`, `lost_image_is_counted_with_reason` ; `present.status` |
| **La latence se mesure sur chaque plateforme, Metal compris**, par les marqueurs du moteur, sans fournisseur de carte graphique | LAT-F8, EX-7 | `bench/latence` sur la machine de mesure (Metal) ; conçu sans être mesuré ailleurs |
| **Redimensionner ne vide jamais la carte graphique**, et rien n'est présenté quand rien ne change | LAT-F12, CL-10, LAT-F11 | test `resize_never_waits_for_gpu_idle` ; C-5 (`bench/scene-immobile-gpu`, part de la présentation : 0 présentation sans image neuve, et les réveils au repos de la table du §6, chacun compté) |
| **Une carte d'entrées qui ne coûte rien quand rien n'arrive**, et dont les durées sont exactes : le travail suit les événements, pas le nombre de lignes ; un appui long se mesure sur l'heure des événements, pas sur le pas ; une ambiguïté se refuse au chargement au lieu de se résoudre par une priorité à l'exécution. Le moteur étudié parcourt, à chaque image, toutes ses liaisons et toutes ses actions, et mesure ses déclencheurs à durée avec le temps de l'image (lu dans son source le 2026-11-27, pour le comparer) | T-JEU-11, T-NON-47 | B10 `bench/carte-entrees` : coût d'un pas sans événement avec 1 000 lignes (attendu : une comparaison par anneau), coût par événement, précision d'un appui long contre l'heure injectée ; non mesuré |

## 2. Exigences reprises des specs

### `presentation-et-latence.md` : les quinze exigences

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` nombre d'images en vol borné, lisible, réglable ; retard par défaut documenté en images | §3.12 : `present.images_in_flight` (`auto`, 1 ou 2), borné par `gpu.images_in_flight_capacity` − 1 ; retard par défaut écrit en images au §3.12 (« Le retard par défaut, en images ») ; lisible par `present.status` |
| `EX-2` échantillonnage après l'attente du limiteur, au plus près de l'usage ; âge mesurable | §3.10 : l'attente du rythme précède le début de l'image, qui relit l'entrée ; la frontière de chaque pas relit l'entrée au moment où elle s'exécute ; l'âge de chaque échantillon est écrit dans les marqueurs (§3.14) |
| `EX-3` horodatage du système et ordre de chaque événement | §3.9 : chaque enregistrement porte son heure et sa source d'heure (`os` ou `reception`), et un numéro d'ordre par producteur ; l'ordre entre producteurs suit l'heure, puis le numéro (§3.10) ; là où la bibliothèque de fenêtres ne donne pas l'heure du système, ce design le dit et prend l'heure de réception sur un fil qui ne fait rien d'autre (§3.2, §3.9) |
| `EX-4` synchronisation verticale vraie, sans synchronisation avec déchirure, fréquence variable ; mode effectif lisible | §3.13 : modes `fifo_paced`, `mailbox`, `fifo`, `immediate` (sous Vulkan, `fifo_paced` prend le FIFO « le plus récent prêt » quand il est lu) ; fréquence variable par capacité lue ; `present.status` rend le mode **effectif** et sa raison |
| `EX-5` aucune attente de présentation ou d'acquisition sans délai ni diagnostic | §3.13 : table des attentes, chacune bornée par un réglage, comptée et dite (`present.wait_overrun`) |
| `EX-6` limiteur précis au rafraîchissement près, sans brûler de processeur | §3.12 : le limiteur ne dort pas sur un minuteur quand un signal de l'écran existe ; le départ tardif ne dort que si la précision **mesurée** de l'attente le permet, sinon l'image part au signal ; l'attente en deux temps n'a qu'une marge active calculée sur la précision mesurée, bornée par un budget de cœur |
| `EX-7` interface de jalons de latence, un fournisseur sur chaque plateforme | §3.14 : `ImageMarkers` sur toutes les plateformes, et les jalons du jeu (`present.milestone.add`) ; §3.15 : `LatencyAssist`, dont le chemin `engine` existe partout |
| `EX-8` résolution dynamique et lissage sans oscillation due au retard de mesure | §3.12 : ce design ne lisse rien par défaut ; il publie le temps GPU avec l'image qu'il mesure (le retard de mesure est donc connu, en images) ; la boucle de résolution est à P3, qui reçoit cette donnée |
| `EX-9` chaque source de saccade de §15.2 observable | §3.14, table « Les neuf sources de saccade et leur compteur » |
| `EX-10` chaque action de §16 a sa commande | §9 ; table « Les actions de la spec §16 » au §9 |
| `EX-11` âge de l'entrée indépendant du genre et de la plateforme, borné à une valeur documentée | §3.10 : une frontière, un chemin ; borne écrite au §3.10 (« L'âge à l'usage, borné ») ; sous Windows, les manettes par GameInput tiennent la même borne qu'une touche (DEC-268, amendement 12) ; **le repli, quand GameInput manque sur la machine, garde un écart déclaré (§13.1)**, et ce repli sert vraisemblablement sur la plupart des machines Windows pendant tout P2 et tant que les fichiers de GameInput ne sont ni livrés ni installés (question 9) |
| `EX-12` mouvement brut sans accélération ni lissage ; tout lissage choisi, jamais actif par défaut | §3.9 : souris brute par plateforme (table des chemins) ; `input.mouse.smoothing` vaut `off` |
| `EX-13` cadence de chaque écran lue à l'exécution et suivie | §3.8 |
| `EX-14` un appui plus bref qu'une image jamais perdu ; ordre gardé | §3.9 : un événement par front (appui, relâche), jamais un état échantillonné ; §3.10 : la frontière applique les fronts dans l'ordre ; sous Windows, GameInput garde une demi-seconde de lectures par manette, chacune datée, et le fil les parcourt toutes : un appui bref donne ses deux fronts, pourvu que l'appareil l'ait rapporté (un appui plus bref que l'intervalle de ses rapports n'est dans aucune lecture : une limite du matériel) (§3.9, DEC-268, amendement 12) ; **le repli, quand GameInput manque sur la machine, garde un écart déclaré (§13.1)**, et ce repli sert vraisemblablement sur la plupart des machines Windows pendant tout P2 et tant que les fichiers de GameInput ne sont ni livrés ni installés (question 9) |
| `EX-15` image de rendu perdue comptée et observable | §3.13 : compteurs par raison ; `gpu.md` §3.20 compte du côté de la surface |

### Les douze questions

| Question | Réponse |
|----------|---------|
| `Q-1` limite simulation et rendu en images, adaptative | La simulation n'attend jamais le rendu (`frame.md` §3.6) ; côté rendu, au plus `present.images_in_flight` images en vol, **une** par défaut quand la mesure dit que le processeur et la carte graphique tiennent ensemble dans la période, deux sinon, avec une hystérésis en durée (§3.12) |
| `Q-2` échantillonnage indépendant de l'image (fil dédié) ; cohérence avec la simulation | **Oui** : chaque producteur (fil de la fenêtre et ses rappels de GameController, fil des manettes, fil des entrées brutes, injection) écrit dans son anneau dès l'arrivée (§3.6, §3.9) ; la simulation lit à **sa** frontière, l'affichage au début de **son** image ; les deux lisent la même suite, chacun avec son curseur, et une entrée n'agit sur la simulation qu'une fois, par la frontière (§3.10) |
| `Q-3` mise à jour tardive de la caméra et de la visée : demandée, pour quels cas | **Oui**, pour la caméra et tout ce que le joueur pilote (`LatePresented`, `frame.md` §3.12) : au début de l'image, puis juste avant la soumission ; à l'exécution par la carte graphique là où la règle de l'API est lue et la permet (§3.11) |
| `Q-4` horloge d'affichage de référence par plateforme, et synchronisation du limiteur | Table des chemins (§3.5, ligne « horloge de l'écran ») : lien d'affichage de Metal ; objet d'attente de DXGI, horloge du compositeur de Windows 11 ; attente de présentation et heures de présentation de Vulkan ; chorégraphe d'Android ; le limiteur n'est qu'un plafond posé sur cette horloge (§3.12) |
| `Q-5` un mode où l'image démarre tard, près de l'échéance ; coût pour la stabilité | **Oui**, `present.late_start.mode = auto` : l'image démarre à l'heure visée moins le travail prévu au centile `present.predict.quantile_permille`, moins une marge ; le risque est une image manquée quand le travail dépasse la prévision : il se mesure (B1) et se lit dans `present.status` (images manquées) ; la marge se règle (§3.12) |
| `Q-6` face à une carte graphique qui limite : baisser la résolution, la cadence, ou limiter la file | **Limiter la file** ici (une image en vol, puis deux seulement si la mesure le demande) et **dire** la cause (`FrameLoad`, `frame.md` §3.16 point 8) ; la résolution se règle en P3 ; la cadence d'image ne baisse jamais d'elle-même : le plafond se pose (réglage), et la fréquence variable absorbe le reste là où elle existe (§3.12) |
| `Q-7` délai maximal et repli des attentes bloquantes | Table des attentes du §3.13 : chaque délai est un réglage dérivé de la période de l'écran lue ; au-delà, l'image est sautée et comptée, l'attente se dit (`present.wait_overrun`), et la surface est recréée si l'API le demande |
| `Q-8` mesurer la latence de bout en bout sans matériel | On ne le prétend pas (DEC-157) : C-7 est la latence **mesurée par le moteur**, de l'heure de l'entrée à l'heure d'affichage que rapporte l'API ; ce qui reste hors de la mesure (pile d'entrée du système avant l'heure, balayage de l'écran) est écrit au §12 ; le banc matériel reste conçu, non lancé |
| `Q-9` traiter la scène immobile à la présentation | **Oui** : sans image neuve, rien n'est présenté (D16) ; la fréquence variable laisse l'écran attendre ; sous FIFO l'écran garde la dernière image ; aucune présentation de la même image deux fois (§3.12) |
| `Q-10` technologies tierces : objectif ou option non bloquante | **Option, derrière une interface** (`LatencyAssist`, §3.15) ; notre pilote de rythme est le chemin présent partout ; les outils des fabricants sont un module (`vendor_latency`) chargé par le pilote (DEC-156) ; la génération d'images est à P3 et exige ce mode actif (T-RND-11) |
| `Q-11` souris échantillonnée plus vite que l'image, fusionnée ; cohérence entre deux consommateurs d'une même image | La souris s'accumule dans des **sommes monotones** avancées à chaque événement par son producteur (ou par l'injection, par addition atomique, §3.9) ; un consommateur lit une différence de sommes entre deux instants : deux consommateurs qui lisent la même image lisent le **même** relevé, pris une fois au début de l'image (`InputSinceBoundary`, §3.10) |
| `Q-12` gérer soi-même la fréquence variable et ProMotion sur macOS, ou s'en remettre au système | **Les deux** : le lien d'affichage de Metal (présent sur tout le plancher d'Apple, macOS 15, iOS et iPadOS 18, DEC-241, tvOS 18 et visionOS 2, DEC-252) reçoit notre plage (`preferredFrameRateRange`) et notre latence voulue ; le système choisit l'instant, notre pilote décide la cadence visée et le démarrage tardif (§3.12) ; la plage lue (`minimumRefreshInterval`, `maximumRefreshInterval`) fixe le plafond (§3.8) |

### Les défauts locaux de la spec

Chaque `LAT-F#` a sa réponse au §7 (seconde table).

### Ce que `rhi.md` demande de ce côté

| Exigence ou question | Prise en compte |
|----------------------|-----------------|
| `Q-6` où vit l'acquisition, quel fil peut l'attendre | `gpu.md` §3.20 la sort de l'encodage ; ce design choisit le fil : le **fil de présentation** de chaque fenêtre (§3.6), qui seul peut attendre, borné (§3.13) |
| `P-12` délai réel d'attente d'une image, nombre d'images en vol, mode non bloquant | délai : borné et mesuré (§3.13) ; images en vol : §3.12 ; Metal : par le lien d'affichage, qui donne l'image prête au lieu de l'attendre (§3.13 ; offert par `gpu.md` §3.20, amendement 1 ligne 11) |
| `CL-4`, `CL-5` attentes qui bloquent un fil de l'image | aucune attente sur un fil de l'image : acquisition et présentation sur le fil de présentation (§3.6) |

### Ce que `gpu.md` §13.6 demande à ce design

| Demande | Réponse |
|---------|---------|
| créer la fenêtre et donner un `SurfaceWindow` qui garde la fenêtre native en vie | §3.7 : `WindowKeepAlive`, qui tient la fenêtre par une possession partagée d'infrastructure ; la règle de l'ordre de destruction est écrite (table d'états du §3.7) |
| détruire la surface dès que le système retire la fenêtre native, avant de rendre la main ; la recréer au retour | §3.7, « La fenêtre retirée par le système » : poignée de main bornée entre le fil de la fenêtre et le fil de présentation |
| publier la plus haute cadence des écrans lus | fait `display.max_refresh_hz` (§3.8) |
| choisir le fil qui acquiert et présente, l'heure de l'acquisition, le mode, le nombre d'images en vol ; appeler `present` ; décrire la passe finale ; le premier aperçu par `copy` | §3.6, §3.12, §3.13 ; passe finale : contrat au §3.13 ; premier aperçu : §14 |
| bâtir `PresentationClock` sur `presented_times` et l'horloge GPU étalonnée ; sous Metal, une heure d'affichage n'est connue qu'après qu'une image gardée l'a reçue, et elle est lue à `acquire`, `link_update` ou `present` : `presented_times()` rend l'historique déjà écrit, sans appel natif (`gpu.md` P149) ; avec `gpu.metal.presented_times = estimate`, les heures sont dites `Estimated` ; lire les comptes de la surface | §3.12, §3.14 |
| borner les images en vol par `completed` et `arm_wake`, jamais par une attente | §3.12, « La borne des images en vol » |
| porter `examples/p2-fenetre` | §12, §14 |
| porter le module `xr` | §3.17 |
| savoir qu'une image sautée n'acquiert rien, qu'une image acquise non présentée est tenue | §3.13 : la présentation n'a rien à rendre au système ; elle s'appuie sur ces deux règles |
| déclarer le fil de présentation à l'ordonnanceur avec son occupation | §3.6 : `spawn_dedicated`, rôle `Service`, `CoreOccupancy::Sleeping` |
| (amendement 5, ligne 13) porter à `bench/pacing` le cas « garde des images présentées contre sans garde » sous Metal | §12, `bancs-L1` |
| (amendement 7, DEC-251) accorder le module `xr` et `t3dd_openxr_bridge` à « la session d'un casque » : la session par `create_xr_session` de la réalisation ouverte, `XrSessionParts` (l'enveloppe `XrSession`, l'attente `openxr::FrameWaiter`, le flot `XrFrameGate`, la surface du runtime), l'instance qui préfère `XR_KHR_vulkan_enable`, les contraintes en simples valeurs (`RuntimeConstraints`), la réouverture d'une fois, PX6 | §3.17, §10 (FX2, FX4, PX6, PX7), §14 (`openxr-pont-L1`, `xr-L1`) ; amendement 2 |
| (retouches de l'amendement 7) la reprise après `gpu.queue_busy` de `XrFrameGate` et d'une surface de runtime : un réglage de marge, avec son défaut et sa provenance, et les comptes des reprises et des images perdues ; `create_xr_session` sur `t3dd-xr-frame` ; le verrou carte par carte | §3.17 (« La reprise après `gpu.queue_busy` »), §9 (`xr.busy_retry_margin_permille`, `xr.status`, `xr.session.create`), §4 (`LostReason::RuntimeQueueBusy`) ; amendement 2 |
| (amendement 7, DEC-252 ; ses retouches) le chemin visionOS : la scène qui ouvre l'espace immersif et donne la couche, le fil de la boucle où vit `CompositorFrameGate`, les heures prédites et les vues reçues comme de simples valeurs, un lot de ce design | §3.17 (« Le casque d'Apple »), §13.1, §13.6, §14 (`xr-L2`) ; amendement 2 |

### Ce que `frame.md` attend de P2

| Attente (`frame.md`) | Réponse |
|----------------------|---------|
| §3.5 : le conducteur reste sur le fil principal ou passe sur un fil dédié | **fil dédié** dès que le module `window` est présent, le fil principal allant à la boucle des événements du système sur toutes les plateformes (§3.6) ; sans fenêtre, rien ne change ; le choix est demandé comme amendement de `frame.md` §3.5 (§13.6), pour que son texte ne reste pas ouvert |
| §3.9, §3.16 point 6 : `PresentationClock` (cadence et plage, heure visée, fin GPU, heure rapportée, génération d'images, `may_follow_sim`), événement de changement d'écran ou de cadence | §3.12 : `PacingClock` le réalise, par plateforme ; il pose l'événement que le conducteur émet (`frame.cadence_changed`) |
| §3.12 : D mesuré sur les vraies heures ; entrée datée par le système ; heure visée donnée à la présentation tardive ; protocole de C-7 et banc | §3.10, §3.12, §3.14, §12 ; le banc s'appelle `bench/latence` (le nom du brief ; `frame.md` §3.12 écrivait `bench/latence-entree`, la même chose : demande d'alignement au §13.6) |
| §3.13 : attente du système avant la lecture de l'entrée ; minuteur haute résolution sous Windows | §3.12 ; §10 (crate-frontière de Windows, dossier préparé par `frame.md` §10) |
| §3.7 nœud 1 (d) : les entrées datées du pas, déjà changées en actions de jeu avant la frontière ; l'état brut des appareils posé pour l'affichage | §3.10 : changées en commandes de jeu **à** la frontière, au tout début du nœud 1, pour que l'âge soit le plus petit ; la forme exacte demande un point d'accroche au début du nœud 1 (demande au §13.6) |
| §3.16 point 6 : `PacingMarkers`, posés toujours, auxquels se branchent les outils des fabricants | §3.14, §3.15 ; un marqueur de plus est demandé (`InputSample`, §13.6) ; les jalons propres au jeu vivent dans nos marqueurs (`present.milestone.add`), l'énumération de `frame.md` restant fermée |
| §3.17 point 6 : visée relue au dernier instant, envoyée comme commande datée sur le pas affiché | §3.10, §3.11 |
| §4 : `InputSinceBoundary` « de P2 » | dans `t3dd_frame` (esquisse au §4, demande 1 du §13.6), codé par le lot `frame-accroche-entrees` de P2 ; `LatePresentation`, qui le reçoit, s'écrit ensuite par `frame-presentation-tardive` (`frame.md` amendement 13, point 95 (f)) ; `t3dd_input` le remplit (`InputGlance`, §4) |

### Ce que le brief et les études verrouillées imposent ici

| Source | Ce qui est demandé ici | Où |
|--------|------------------------|-----|
| brief P2, surface minimale | créer et fermer une fenêtre, changer le mode de présentation, régler le limiteur et les images en vol, lire les marqueurs, injecter un événement d'entrée par le même chemin | §9 |
| `etude-affichage-latence.md` R1 à R10 | pilote de rythme (R1), attente du système et une image en vol (R2), interface de basse latence (R3), fil d'entrée (R4), late latching et reprojection (R5), plafond VRR (R6), HDR par profil (R7), génération d'images comptée à part (R8), mesure sur tous les chemins (R9), limiteur mesuré (R10) | §3.10 à §3.15 ; §8 |
| `etude-code-de-jeu.md` §4.3, §9.1 (T-JEU-11, T-JEU-13, T-NON-47, T-NON-51) ; DEC-206 (XAG 107 comme plancher, sous nos noms) | interfaces d'entrée par plateforme derrière la carte ; échantillon lu au dernier instant ; une carte à nous, ni les noms ni le découpage de la couche d'entrées du moteur étudié ; remappage en jeu de toute commande, inversion par manche, bascule et maintien automatique, sensibilité réglable d'au moins ±50 % ; licences des bibliothèques de manettes contre `deny.toml` | §3.9, §3.10, §10 |
| `etude-interface-jeu.md` §6 (T-UI-7, T-UI-9) | réglages système d'accessibilité, zones sûres, manette, tactile, méthode de saisie, HDR et blanc de papier, curseur matériel ; presse-papiers | §3.18, §3.9, §3.13 ; presse-papiers : écart §13.1 |
| `etude-editeur.md` (T-EDI-6) | une surface et un rythme par fenêtre, rien au repos | §3.16 |
| `etude-usages-hors-jeu.md` (T-XR-1, T-XR-2, T-XR-5 à T-XR-7, T-PV-4, T-PV-5) | module `xr` ; chemin visionOS (DEC-184) **écrit et bloqué** (amendement 2 : la réception de la couche par une application en Rust n'est pas établie), écart au §13.1 ; rotation seule, regard et mains jamais journalisés, latence de casque publiée de la pose à la soumission ; barrière de présentation de grappe | §3.17 ; T-PV : §3.13 (« La barrière de présentation d'une grappe ») |
| `etude-brevets-rendu.md` (T-LAT-14, T-NON-4, T-NON-8, T-NON-21) | rotation seule, pas de décalage de position avec remplissage avant avis ; aucun chemin maison sur la carte graphique ; aucune fovéation pilotée par le regard | §3.11, §8 |
| `etude-p1-ordonnanceur-frame.md` (T-CPU-17, T-CPU-21) | attente précise propre à Windows ; défaut de `follow_sim` décidé en P2 | §3.12 ; §10 ; défaut de `follow_sim` : §3.12 et TM-P1 (§13.2) |


## 3. Architecture

### 3.1 Vue d'ensemble

```text
 fil principal (t3dd-window, attaché « Main ») ── la boucle des événements du système (winit), et seulement ce que le système y exige
   │  chaque événement : daté, copié dans un enregistrement de 64 octets, poussé dans son anneau (aucune allocation à nous)
   │  demandes de fenêtre (créer, régler, détruire) reçues par une file, appliquées entre deux tours
   │  sous Apple, aussi : rappels de GameController, mises à jour du lien d'affichage (le délégué de la frontière Metal :
   │  dépôt dans le puits, puis unpark du fil de présentation), appels de la couche (création et pose du lien, taille,
   │  destruction) sur la surface prêtée par le fil de présentation, réglages du lien par son contrôle, sans prêt
   ▼
 anneaux d'entrée, un par producteur, un seul écrivain chacun ◄── fil des manettes (t3dd-input-pad, là où gilrs sert : Linux ; le repli de Windows)
   │                                                              ◄── fil des entrées brutes (Windows, t3dd-input-raw)
   │                                                              ◄── GameInput (Windows), lu par le fil des entrées brutes à l'arrivée de chaque lecture, datée par le système
   │                                                              ◄── en repli seulement (GameInput absent) : XInput, lu par ce fil juste avant chaque frontière de pas et chaque départ d'image
   │                                                              ◄── rappels de GameController (Apple, sur le fil principal)
   │                                                              ◄── injection par commande (input.event.simulate, file à plusieurs écrivains)
   │  + sommes monotones des axes et tableau des derniers états (lecture sans verrou, sans consommer)
   ├────────────► frontière de chaque pas (nœud 1 de frame.md) : la carte d'entrées → commandes de jeu datées du pas
   └────────────► début de chaque image (lot d'image) : InputSinceBoundary → présentation tardive (caméra, visée)

 fil de présentation d'une fenêtre (t3dd-present-<n>, dédié, « Sleeping »)
   attend le signal de l'écran (borné) ─► départ tardif (dort seulement si l'attente mesurée le permet) ─► réveille le conducteur
   reçoit « image N soumise » ─► acquiert (borné) ─► GpuSurface::present ─► lit les heures d'affichage ─► marqueurs
   possède la GpuSurface (gpu.md) ; la recrée hors de l'image ; la prête au fil principal pour les appels de la couche d'Apple

 conducteur (frame.md, fil dédié dès qu'il y a une fenêtre) ── demande à l'étage de sortie (PresentStage) si une image est due
```

Cinq idées portent le design.

1. **Le fil principal reçoit, et ne fait que ce que le système y exige.** Sur toutes les
   plateformes, la boucle des événements du système tourne sur le fil principal. C'est un
   **choix**, pour une règle unique : winit l'impose sous macOS, iOS et Android, et le permet
   ailleurs sur un autre fil par une option (W3) ; une seule règle partout évite deux manières de
   parler aux fenêtres (l'autre voie est au §11, avec son coût). Ce fil ne fait aucun travail du
   jeu : un événement est daté à sa réception par un fil qui dormait. Il partage pourtant son
   temps avec ce que le système met sur lui (sous Apple : rappels de GameController, lien
   d'affichage, appels de la couche ; partout : demandes de fenêtre, relectures des écrans) ; la
   table du §3.6 le dit, et B6 mesure le temps qu'il passe hors de la réception. Le moteur étudié
   traitait une partie des événements **après** la simulation de l'image (LAT-F3).
2. **Des anneaux à un seul écrivain, deux lecteurs à curseurs distincts.** Chaque producteur
   écrit dans son anneau, sans verrou ; la frontière des pas consomme les événements (chacun
   agit une fois sur la simulation) ; le début de l'image lit **sans consommer** les sommes
   des axes et les derniers états (la caméra). Deux lecteurs, aucune contention.
3. **L'entrée est échantillonnée là où elle sert.** Pas de « pompage » unique en début
   d'image : la simulation lit à **sa** frontière, juste avant d'appliquer les actions du pas ;
   l'affichage relit au début de l'image, puis juste avant la soumission.
4. **Le rythme vient de l'écran, pas d'un sommeil.** Le fil de présentation attend le signal
   que donne la plateforme (lien d'affichage, objet d'attente, attente de présentation,
   chorégraphe), décale le départ de l'image du travail prévu, et réveille le conducteur ; le
   conducteur ne dort jamais sur un minuteur pour une image quand un signal de l'écran existe.
5. **Tout ce qui attend est borné, compté, et sur un fil qui a le droit d'attendre.** Aucun
   worker de l'image n'attend ; le fil de présentation attend, toujours avec un délai, et le
   dit quand il dépasse.

### 3.2 Ce que la documentation établit (vérifié le 2026-11-27)

Chaque affirmation dit sa source ; ce qui n'a pas pu être établi est écrit « non établi »,
avec le lot qui le lèvera. Un fil de forum n'est jamais une source d'autorité.

**Sources lues** (consultées le 2026-11-27 ; aucune requête n'a porté le nom du projet) :

| Repère | Source | Adresse |
|--------|--------|---------|
| W1 | crates.io, versions de `winit` (0.30.13 du 2026-03-02, dernière stable ; 0.31.0-beta.4 du 2026-10-24), licence Apache-2.0 | https://crates.io/api/v1/crates/winit |
| W2 | crates.io, dépendances de `winit` 0.30.13 (48 dépendances normales, par cible) | https://crates.io/api/v1/crates/winit/0.30.13/dependencies |
| W3 | docs.rs, `EventLoopBuilder::build` de `winit` 0.30.13 : créer la boucle hors du fil principal panique **par défaut** ; sous Windows, X11 et Wayland, une option de la plateforme (`with_any_thread`) la permet sur un autre fil ; sous macOS et iOS, le fil principal est exigé ; Android : construite avec l'`AndroidApp` de `android_main` | https://docs.rs/winit/0.30.13/winit/event_loop/struct.EventLoopBuilder.html |
| W4 | docs.rs, `Window` de `winit` 0.30.13 : `Send + Sync` ; sur macOS, iOS et le Web, un appel venu d'un autre fil s'exécute sur le fil principal et **le fil appelant peut être bloqué** ; `pre_present_notify` n'agit que sous Wayland | https://docs.rs/winit/0.30.13/winit/window/struct.Window.html |
| W5 | docs.rs, `WindowEvent` de `winit` 0.30.13 : `Occluded` absent sous Android, Wayland, Windows ; `Touch` absent sous macOS ; `Ime` absent sous iOS, Android, Web | https://docs.rs/winit/0.30.13/winit/event/enum.WindowEvent.html |
| W6 | docs.rs, `DeviceEvent` de `winit` 0.30.13 : `MouseMotion` est « le mouvement physique brut, non filtré », en unités non précisées ; livré quel que soit le focus | https://docs.rs/winit/0.30.13/winit/event/enum.DeviceEvent.html |
| W7 | demande de fusion n° 4562 de `winit` (ouverte, à l'état de brouillon, dernière activité le 2026-07-04) : ajout d'un horodatage aux événements, venu du système sous AppKit, X11 et Wayland, **pris à la réception** sous Windows, Android, iOS et le Web | https://github.com/rust-windowing/winit/pull/4562 |
| G1 | crates.io, `gilrs` 0.11.2 du 2026-05-30, Apache-2.0/MIT ; docs.rs : `next_event`, `next_event_blocking(timeout)` (panique sur le Web), `Gilrs` est `Send` mais pas `Sync` | https://crates.io/api/v1/crates/gilrs ; https://docs.rs/gilrs/0.11.2/gilrs/struct.Gilrs.html |
| G2 | source de `gilrs-core` (dernière version publiée) : macOS, un fil `gilrs` qui fait tourner la boucle de l'IOHIDManager ; Windows (Windows.Gaming.Input), un fil `gilrs` qui interroge **toutes les 8 ms** (constante du source) et date chaque événement par l'heure murale ; Linux, un fil `gilrs` pour le branchement (udev ou inotify), la lecture des appareils sur le fil appelant (epoll), datée par l'heure du noyau ; ce qui arrête ces fils quand l'objet de gilrs est lâché n'a **pas** été lu | https://docs.rs/crate/gilrs-core/latest/source/src/platform/macos/gamepad.rs ; `…/windows_wgi/gamepad.rs` ; `…/linux/gamepad.rs` |
| G3 | `gilrs-core` 0.6.8 : options `wgi` (par défaut) et `xinput` (qui tire `rusty-xinput` et `winapi`) ; le chemin XInput lance lui aussi un fil `gilrs` qui interroge toutes les **10 ms** (`EVENT_THREAD_SLEEP_TIME`) et sonde les cases vides une fois sur cent tours (`ITERATIONS_TO_CHECK_IF_CONNECTED`), soit environ chaque seconde | https://docs.rs/crate/gilrs-core/latest/source/Cargo.toml.orig ; https://docs.rs/crate/gilrs-core/latest/source/src/platform/windows_xinput/gamepad.rs |
| G4 | crates.io, `rusty-xinput` 1.3.0 du 2023-12-17, Zlib OR Apache-2.0 OR MIT : « chargement dynamique sûr de XInput » ; un appel quand la bibliothèque manque rend une erreur ; le numéro de paquet de l'état dit si l'état a changé entre deux lectures ; dépend de `winapi` 0.3 | https://crates.io/api/v1/crates/rusty-xinput ; https://docs.rs/crate/rusty-xinput/1.3.0/source/src/lib.rs |
| L1 | crates.io, `evdev` 0.13.2 du 2025-09-15, Apache-2.0 OR MIT : l'interface evdev de Linux | https://crates.io/api/v1/crates/evdev |
| L2 | `libudev-zero` : remplaçant de `libudev` sans démon, licence ISC (fiche du paquet d'Alpine) ; l'auteur dit qu'il ne porte pas tout `libudev` | https://github.com/illiliti/libudev-zero ; https://pkgs.alpinelinux.org/package/v3.21/community/x86_64/libudev-zero |
| A1 | docs.rs, `objc2-app-kit` 0.3.2, `NSScreen` : `maximumFramesPerSecond`, `minimumRefreshInterval`, `maximumRefreshInterval`, `displayUpdateGranularity`, les trois marges EDR sont des fonctions **sûres** ; `screens` demande le marqueur du fil principal | https://docs.rs/objc2-app-kit/latest/objc2_app_kit/struct.NSScreen.html |
| A2 | docs.rs, `objc2-game-controller` 0.3.2, `GCMouseInput` : `setMouseMovedHandler` et les lectures des boutons sont **non sûres** | https://docs.rs/objc2-game-controller/latest/objc2_game_controller/struct.GCMouseInput.html |
| A5 | Apple, `NSApplication.didChangeScreenParametersNotification` : postée quand la configuration des écrans change (branchement, résolution, disposition), « sur l'acteur principal », sans dictionnaire | https://developer.apple.com/documentation/appkit/nsapplication/didchangescreenparametersnotification.md |
| A3 | Apple, `CAMetalDisplayLink` (macOS 14, iOS 17, tvOS 17, visionOS 1 ; donc présent sur tout le plancher d'Apple du moteur, macOS 15, iOS et iPadOS 18, DEC-241, tvOS 18 et visionOS 2, DEC-252, que `gpu.md` ouvre depuis son amendement 7) : le système appelle le délégué selon `preferredFrameRateRange` et `preferredFrameLatency` ; lien posé sur une boucle d'exécution ; le texte demande d'engager le travail de la couche avant de présenter l'image ; `CAMetalDisplayLink.Update` donne `drawable`, `targetTimestamp` (échéance de rendu) et `targetPresentationTimestamp` (heure d'affichage estimée) | https://developer.apple.com/documentation/quartzcore/cametaldisplaylink.md ; https://developer.apple.com/documentation/quartzcore/cametaldisplaylink/update.md |
| A4 | docs.rs, `objc2-quartz-core`, `CAMetalDisplayLink` : création, délégué, latence, plage, pause sûrs ; `addToRunLoop_forMode` non sûr | https://docs.rs/objc2-quartz-core/latest/objc2_quartz_core/struct.CAMetalDisplayLink.html |
| A6 | Apple, `metalDisplayLink(_:needsUpdate:)` du délégué du lien (lue le 2026-11-28, ici et par `gpu.md` amendement 4, ligne 2), en avertissement : « employer, à la place de `present()`, des méthodes qui visent la présentation à une heure donnée provoque une assertion quand on les emploie avec un `CAMetalDisplayLink` » ; la page ne nomme pas ces méthodes, et ne dit pas sur quel fil le délégué est appelé | https://developer.apple.com/documentation/quartzcore/cametaldisplaylinkdelegate/metaldisplaylink(_:needsupdate:) |
| U1 | bibliothèque standard de Rust, `std::thread::park` (lue le 2026-11-28) : un jeton par fil ; « `unpark` suivi de `park` fait revenir le second appel tout de suite », à condition que cet `unpark` vienne après tout `park` fait par d'autres structures sur le même fil ; retours fallacieux possibles ; « les appels à `unpark` se synchronisent avec les appels à `park` » (relâcher, puis acquérir) ; `park_timeout` borne l'attente | https://doc.rust-lang.org/std/thread/fn.park.html |
| A7 | Apple, `maximumDrawableCount` de `CAMetalLayer` (lue le 2026-11-28) : « on ne peut lui donner que 2 ou 3 ; une autre valeur est ignorée par Core Animation, qui lève une exception » ; défaut 3 | https://developer.apple.com/documentation/quartzcore/cametallayer/maximumdrawablecount |
| K1 | Khronos, `VK_EXT_present_timing` (n° 209, révision 3, ratifiée, modifiée le 2024-10-09 ; dépend de `VK_KHR_present_id2`, `VK_KHR_calibrated_timestamps`) : durée de rafraîchissement, fixe ou variable, retours d'heures de présentation, heure cible « pas avant » | https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_present_timing.html |
| K2 | Khronos, `VK_KHR_present_wait2` (n° 481, ratifiée, modifiée le 2025-05-30) : attente de la fin d'une présentation par son identifiant, avec délai ; une attente réussie pour N vaut pour tout identifiant ≤ N | https://docs.vulkan.org/refpages/latest/refpages/source/VK_KHR_present_wait2.html |
| K3 | Khronos, `VK_KHR_swapchain_maintenance1` (n° 488, ratifiée, modifiée le 2025-03-31) : clôture par présentation, changement de mode à chaque présentation **sans recréer la chaîne**, mise à l'échelle, rendu d'images acquises sans les présenter | https://docs.vulkan.org/refpages/latest/refpages/source/VK_KHR_swapchain_maintenance1.html |
| K4 | Khronos, `VK_EXT_present_mode_fifo_latest_ready`, promue en KHR (étude, S34) | https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_present_mode_fifo_latest_ready.html |
| M7 | Microsoft, « Window Features » (mise à jour le 2026-02-21) : une fenêtre de messages seulement « ne reçoit pas les messages diffusés » ; `WM_DISPLAYCHANGE` (mise à jour le 2024-01-06) : envoyé quand la résolution d'un écran change, « seulement aux fenêtres de niveau supérieur » | https://learn.microsoft.com/en-us/windows/win32/winmsg/window-features ; https://learn.microsoft.com/en-us/windows/win32/gdi/wm-displaychange |
| M1 | Microsoft, `RegisterRawInputDevices` (page mise à jour le 2025-07-01) : « **une seule fenêtre par classe d'appareil d'entrée brute** peut être inscrite dans un processus (celle du dernier appel) » | https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerrawinputdevices |
| M2 | Microsoft, entrée brute, lecture tamponnée pour les appareils à haute fréquence (étude, S31, mise à jour le 2026-03-18) | https://learn.microsoft.com/en-us/windows/win32/inputdev/about-raw-input |
| M3 | Microsoft, `SetTargetTime` du gestionnaire de présentation de Windows (l'interface `PresentationManager` de l'API de composition) (Windows 11, build 22000) : heure cible de la présentation suivante, gardée d'une présentation à l'autre ; page d'ensemble : la chaîne d'échange de composition vise une heure, ce que DXGI n'offre pas ; WDDM 2.0, Windows 11 22000.194 ; WDDM 3.0 pour le chemin le plus rapide ; prévoir un repli DXGI | https://learn.microsoft.com/en-us/windows/win32/api/presentation/nf-presentation-ipresentationmanager-settargettime ; https://learn.microsoft.com/en-us/windows/win32/comp_swapchain/comp-swapchain |
| M4 | Microsoft, `DCompositionWaitForCompositorClock` (Windows 11, build 22000) : arrête un fil jusqu'au signal suivant de l'horloge du compositeur ; écran éteint : retour immédiat, « présentation occultée » | https://learn.microsoft.com/windows/win32/api/dcomp/nf-dcomp-dcompositionwaitforcompositorclock |
| M5 | Microsoft, objet d'attente de latence de DXGI et modèle à bascule (étude, S4 mise à jour le 2025-06-10, S5 le 2026-04-15, S6 le 2025-04-15) | adresses de l'étude, §11 |
| M6 | NuGet, `Microsoft.GameInput` : redistribuable sous la licence de redistribution de Microsoft (version 3.2.134) ; en-tête public et bibliothèque statique passés sous MIT (version 3.5.268) ; le redistribuable doit être livré avec le jeu (version 4.0.302) ; **relue le 2026-11-30 (amendement 12) : GI1 à GI5 la remplacent** | https://www.nuget.org/packages/microsoft.gameinput ; https://feed.nuget.org/packages/Microsoft.GameInput/3.2.134/License |
| GI1 | NuGet, `Microsoft.GameInput` (lu le 2026-11-30, amendement 12) : dernière version **4.1.315 du 2026-11-23** (4.0.300 du 2026-10-15, 3.5.268 du 2026-08-04) ; « une API d'entrée qui expose les appareils de tout genre par une seule interface », par lecture courante ou par rappels, vibrations et retour de force ; notes de version : 3.3 (palettes, ARM), 3.5 (en-tête public et bibliothèque statique passés sous **MIT**, en-tête compagnon de la manette DualSense), 4.0 (le moteur d'exécution livrable **à côté du jeu**, manette Switch Pro, écrans tactiles), 4.1 (une interface d'automatisation pour des entrées synthétiques en essai, la manette Steam) ; PC : Windows 10 19H1 (mai 2019) et après, x64 et Arm64 (x86 limité) ; Xbox par le GDK 2510 et après | https://www.nuget.org/packages/Microsoft.GameInput |
| GI2 | NuGet, la licence du paquet 4.1.315 (lue le 2026-11-30) : « Microsoft Software License Terms » du redistribuable GameInput ; copier et distribuer le code distribuable avec ses applications, à condition d'y ajouter une fonction principale importante, de faire accepter aux distributeurs et aux joueurs des termes qui protègent ce code au moins autant, de garantir Microsoft contre les réclamations liées à l'application, de ne pas employer ses marques, de ne pas mettre ce code sous une licence qui en exigerait la publication des sources ; ni ingénierie inverse, ni distribution seule ; le logiciel peut envoyer des données d'usage à Microsoft et se mettre à jour de lui-même | https://www.nuget.org/packages/Microsoft.GameInput/4.1.315/License |
| GI3 | Microsoft, versions de l'API GameInput (page du 2026-10-29) : chaque version dans son espace de noms (v1 à v4), une interface par version, un moteur d'exécution récent sert toutes les versions plus anciennes ; sur PC, le redistribuable le plus récent doit accompagner le jeu, **ou, depuis 4.0, le moteur d'exécution livré à côté de l'exécutable** ; v4 : propriétés de l'appareil par accesseurs, avis d'appareil (`GameInputDeviceEvent`), boutons du système en lectures, `UnregisterCallback` permis dans un rappel | https://learn.microsoft.com/en-us/gaming/gdk/_content/gc/input/overviews/input-versioning |
| GI4 | Microsoft, le moteur d'exécution livré à côté du jeu (page du 2026-10-29) : `GameInputRedist.dll` et l'aide `GameInputRawInputProxy.exe` (clavier et souris) par architecture ; **le chargeur prend, de trois moteurs (celui de Windows, `GameInput.dll` du dossier du système ; le redistribuable installé ; celui du dossier de l'exécutable), celui de la plus haute version de fichier** ; une copie de la mauvaise architecture rend `0x800700D8` ; limites sans le redistribuable installé : le focus n'est pas géré par le service (un appareil peut livrer hors du focus), pas d'entrée en arrière-plan ; « installer le redistribuable reste la voie préférée » | https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/input/overviews/input-agility-redistributable |
| GI5 | Microsoft, GameInput par NuGet (page du 2026-10-29) : « les versions modernes de Windows portent GameInput d'origine », mais le jeu doit livrer le redistribuable (`GameInputRedist.msi`, dans le paquet, jamais installé de lui-même ; il refuse de rétrograder une version plus récente) ; installation par `winget install Microsoft.GameInput` pour le développement | https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/input/overviews/input-nuget |
| GI6 | Microsoft, `GameInputInitialize` (page du 2026-10-21) : l'identifiant d'interface choisit la version de l'API ; `E_NOINTERFACE` si le moteur d'exécution ne porte pas cette version ; un moteur trop ancien pour exporter cette fonction ne sert que la v0 ; une seule instance par processus | https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/input/gameinput/functions/gameinputinitialize |
| GI7 | Microsoft, l'interface principale de GameInput et ses méthodes (pages du 2025-10-21 au 2026-10-21) : lecture courante, **lecture suivante et précédente dans un historique qui garde une demi-seconde de lectures par appareil** (au-delà, la lecture de référence n'y est plus) ; un rappel de lecture n'est pas appelé pour l'état déjà là, seulement pour les changements suivants ; l'heure d'une lecture en **microsecondes, « quand l'entrée a été faite »**, et l'heure courante de GameInput pour la comparer ; **la base de cette horloge n'est pas écrite** | https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/input/gameinput/interfaces/igameinput/igameinput ; `…/methods/igameinput_getnextreading` ; `…/methods/igameinput_registerreadingcallback` ; `…/igameinputreading/methods/igameinputreading_gettimestamp` ; `…/igameinput/methods/igameinput_getcurrenttimestamp` |
| GI8 | Microsoft, rappels et files de travail de GameInput (pages du 2026-10-21 et du 2022-08-01, mise à jour le 2026-07-07) : rappels appelés un à la fois, dans l'ordre des heures, au plus 64 ; par défaut sur **un fil de GameInput** (priorité au-dessus de la normale) ; un **répartiteur** (`CreateDispatcher`) rend la main à l'application : sa poignée d'attente « signale quand du travail est disponible », `Dispatch(quota)` en exécute au moins un élément et dit s'il en reste ; retirer un rappel attend la fin d'un rappel en cours sur un autre fil | https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/input/advanced/input-advanced-topics ; https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/input/advanced/input-callbacks ; https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/input/advanced/input-work-queues ; https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/input/gameinput/interfaces/igameinputdispatcher/igameinputdispatcher ; `…/methods/igameinputdispatcher_openwaithandle` ; `…/methods/igameinputdispatcher_dispatch` |
| GI9 | Microsoft, appareils de GameInput (pages du 2026-10-21) et annonce de la GDC 2025 (2025-03-17) : familles Xbox One (pilotes GIP et XInputHID), Xbox 360 (pilote XUSB22), HID générique ; les appareils HID lus comme manette, volant, manche de vol, stick d'arcade, par des **correspondances inscrites au registre** (« des centaines d'appareils HID ») ; identifiant d'appareil stable ; avis d'arrivée, de départ et de changement par rappel, l'énumération faite par le même rappel ; `SetRumbleState` : quatre moteurs de 0 à 1, appliqués seulement quand l'application a le focus | https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/input/overviews/input-devices ; https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/input/gameinput/enums/gameinputdevicefamily ; https://developer.microsoft.com/en-us/games/articles/2025/03/gdc-2025-gameinput-pc-expands-to-meet-your-needs/ ; https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/input/gameinput/interfaces/igameinputdevice/methods/igameinputdevice_setrumblestate |
| GI10 | source de `gilrs-core` 0.6.8, chemin Windows.Gaming.Input, lu le 2026-11-30 dans le cache de cargo de la machine (amendement 12) : le fil `gilrs` refait la liste des manettes et **dort 8 ms à chaque tour, qu'une manette soit branchée ou non** ; deux lectures d'une manette se comparent par leur heure et seules leurs différences deviennent des événements : **un appui et son relâché entre deux tours ne donnent rien, sans compte** ; la destruction de l'objet arrête et attend son fil | `~/.cargo/registry/src/…/gilrs-core-0.6.8/src/platform/windows_wgi/gamepad.rs` |
| GI11 | recherches du 2026-11-30 (amendement 12) : l'API de crates.io (noms `gameinput`, `game-input`, `gameinput-sys`, `gameinput-rs`, `windows-gameinput`, `microsoft-gameinput`, et la recherche « gameinput ») ne rend **aucune crate de GameInput** ; le source de `windows` 0.62.2 (cache de la machine) n'a **aucun** type ni fonction de GameInput (ses modules `Gaming` sont Windows.Gaming.Input, une autre API) | https://crates.io/api/v1/crates?q=gameinput ; `~/.cargo/registry/src/…/windows-0.62.2/src/Windows/` |
| GI12 | Microsoft, pages lues en entier le 2026-11-30 pour la troisième conformité (amendement 12, point 11 et suivants) : **`Dispatch`** (page du 2025-10-21, mise à jour le 2026-03-07) : la quote-part est « une cible, pas une limite garantie » ; au moins un élément exécuté même à quote-part nulle ; **rend vrai s'il reste du travail en file, faux sinon** ; **la poignée d'attente** (même date) : elle « signale quand du travail est disponible » ; **rien n'est écrit sur la façon dont elle se réarme** (remise à zéro d'elle-même au réveil, ou par `Dispatch`, ou jamais) ; **les files de travail** (page du 2022-08-01, mise à jour le 2026-07-07) : par défaut, GameInput crée **un fil de travail à lui**, de priorité au-dessus de la normale ; tant que l'application tient le répartiteur, elle garde la main ; **quand toutes les références au répartiteur sont rendues, GameInput revient à son fil interne** ; rien n'est écrit sur ses autres fils ni sur ce qui reste après la dernière interface rendue ; **l'inscription du rappel d'appareils en v4** (page du 2026-10-21, mise à jour le 2026-11-04) : « l'énumération des appareils est **toujours asynchrone** » : les appareils déjà branchés arrivent par le même rappel, après l'inscription, dans l'ordre des évènements ; l'énumération bloquante des versions 3 et avant est **retirée en v4** (page de l'ancienne énumération, même date) ; **le retrait d'un rappel en v4** (même date) : depuis le fil du répartiteur ou depuis un rappel, il n'attend pas ; hors d'un rappel et depuis un autre fil, il attend la fin du rappel en cours ; **les rappels** (page du 2026-10-21) : un à la fois, dans l'ordre des heures, au plus 64 ; en v4, la page des rappels montre le seuil analogique du rappel de lecture, la page de référence non ; **les bases** (page du 2026-10-21) : tous les objets sont « agiles » (aucun modèle de fil) ; l'historique garde une demi-seconde ; « la lecture la plus récente de chaque appareil branché reste toujours lisible » | https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/input/gameinput/interfaces/igameinputdispatcher/methods/igameinputdispatcher_dispatch ; `…/igameinputdispatcher/methods/igameinputdispatcher_openwaithandle` ; https://learn.microsoft.com/en-gb/gaming/gdk/_content/gc/input/advanced/input-work-queues ; https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/input/gameinput/interfaces/igameinput/methods/igameinput_registerdevicecallback ; https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/input/gameinput/enums/gameinputenumerationkind ; `…/igameinput/methods/igameinput_unregistercallback` ; `…/igameinput/methods/igameinput_registerreadingcallback` ; https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/input/advanced/input-callbacks ; https://learn.microsoft.com/en-gb/gaming/gdk/_content/gc/input/overviews/input-fundamentals |
| D1 | Android, le chorégraphe du NDK (`Choreographer`) : son rappel `postVsyncCallback` et les heures de présentation attendues et échéances par chronologie (niveau d'API 33) ; rappel de changement de cadence (niveau 30, cohérent avec le gestionnaire d'écrans dès 31) ; `getInstance` du chorégraphe sur un fil qui a un `Looper` du NDK ; horloge `CLOCK_MONOTONIC` | https://developer.android.com/ndk/reference/group/choreographer |
| X1 | crates.io, `openxr` 0.22.0 du 2026-09-17, MIT OR Apache-2.0, « liaisons de haut niveau, en grande partie sûres » ; docs.rs : `Instance::create_session` est **non sûre** | https://crates.io/api/v1/crates/openxr ; https://docs.rs/openxr/latest/openxr/struct.Instance.html |
| X2 | source de `openxr` 0.22.0 (lu le 2026-11-29, amendement 2) : `Instance` est une possession partagée de son état, qui tient le chargeur (`entry`) et détruit l'instance native à la dernière copie, le chargeur lâché après ; la session de la crate tient son instance (`SessionInner`, lu par `gpu.md`, amendement 7) | https://docs.rs/crate/openxr/0.22.0/source/src/instance.rs |
| W8 | scripts de construction de `winit` 0.30.13 et 0.31.0-beta.4, lus dans le cache de cargo de la machine le 2026-11-29 (amendement 2) : en 0.30.13, le chemin d'UIKit ne vaut que pour `target_os = "ios"`, et tvOS et visionOS tomberaient dans le chemin d'Unix libre (X11, Wayland) : **aucun chemin pour eux** ; en 0.31.0-beta.4, le chemin d'UIKit (`winit-uikit`) vaut pour tout système d'Apple autre que macOS ; crates.io : 0.30.13 reste la dernière version stable (lu le même jour) | https://crates.io/api/v1/crates/winit |
| C1 | Apple, services de composition (lu le 2026-11-29, amendement 2) : la couche (`LayerRenderer`, le type C `cp_layer_renderer_t`) est donnée à l'application par une scène SwiftUI, `CompositorLayer`, contenu d'un espace immersif ; « une application immersive en Metal commence en SwiftUI » (session WWDC 2025 n° 294) ; la même couche existe sous macOS 26 (rendu d'un Mac vers un casque) | https://developer.apple.com/documentation/compositorservices/compositorlayer.md ; https://developer.apple.com/documentation/compositorservices/cp_layer_renderer_t.md ; https://developer.apple.com/videos/play/wwdc2025/294 |
| C2 | SDK visionOS 27.2 de la machine (lu le 2026-11-29, amendement 2) : l'en-tête des scènes d'UIKit déclare un rôle de session de scène pour un espace immersif (visionOS 1.0, absent ailleurs), sans moyen écrit d'en tirer une couche ; les en-têtes des services de composition donnent, en C, l'image suivante, la prévision de ses heures (heure optimale de lecture de l'entrée, échéance de rendu, heure de présentation), une attente jusqu'à une heure, la mise à jour et la soumission, et la pose de l'appareil posée sur l'image comme un objet d'ARKit (« prédire l'ancre de l'appareil à l'avance ») ; l'état de la couche (en pause, en marche, invalidée) | SDK de la machine (Xcode, visionOS 27.2) |
| C3 | forum des développeurs d'Apple, fil n° 749615 (avril 2024, **sans réponse d'Apple** : pas une source d'autorité) : une application qui demande la session d'espace immersif par UIKit se la voit refuser, ou la reçoit sans scène ; aucune voie sans SwiftUI n'y est donnée | https://developer.apple.com/forums/thread/749615 |
| I1 | Valve, Steamworks, Steam Input : le jeu déclare ses actions (numériques, analogiques) et ses **ensembles d'actions** dans un fichier de manifeste ; des **couches** d'ensemble s'ajoutent à l'ensemble actif et en remplacent des liaisons ; le joueur lie les actions dans l'interface du système ; les actions se demandent par nom une fois au démarrage, puis par poignée entière | https://partner.steamgames.com/doc/features/steam_controller/concepts ; https://partner.steamgames.com/doc/features/steam_controller/action_set_layers ; https://partner.steamgames.com/doc/features/steam_controller/iga_file |
| I2 | Godot, `InputMap` (4.4 à 4.7) : une action nommée reçoit des événements d'entrée (`action_add_event`) et porte **une zone morte par action** (0,2 par défaut depuis 4.4, 0,5 avant) | https://docs.godotengine.org/en/4.4/classes/class_inputmap.html |
| I3 | `leafwing-input-manager` (docs.rs) : une énumération d'actions du jeu (`Actionlike`), une `InputMap` par entité, et des **conflits résolus à l'exécution** : par défaut, la plus grande combinaison de boutons l'emporte (`ClashStrategy`) | https://docs.rs/leafwing-input-manager/latest/leafwing_input_manager/input_map/struct.InputMap.html |
| I4 | SDL3, l'en-tête de la manette : une disposition commune de la manette, dont les quatre boutons de face nommés par leur **position** (sud, est, ouest, nord), et des chaînes de correspondance par appareil | https://wiki.libsdl.org/SDL3/SDL_AddGamepadMapping ; https://wiki.libsdl.org/SDL3/SDL_GetGamepadButtonFromString |
| I5 | Visual Studio Code, raccourcis : chaque raccourci porte une condition `when` sur des **clés de contexte** que l'application pose ; le fichier se relit à chaud | https://code.visualstudio.com/api/references/when-clause-contexts ; https://code.visualstudio.com/docs/configure/keybindings |
| H1 | UIT-R BT.2408 : blanc de référence HDR (carte blanche à 100 % de réflectance) à 203 cd/m², qui sert aussi de blanc des graphismes (édition 0 de 2017, tableau lu par résumé ; édition 9 de mars 2026, sommaire) ; W3C, *CSS Color HDR Module Level 1* (brouillon du 2026-09-07) : 203 cd/m², valeur nominale | https://www.itu.int/dms_pub/itu-r/opb/rep/R-REP-BT.2408-2017-MSW-E.docx ; https://www.itu.int/dms_pub/itu-r/opb/rep/R-REP-BT.2408-9-2026-TOC-HTM-E.htm ; https://www.w3.org/TR/2026/WD-css-color-hdr-1-20260907/ |

**Ce qui en découle pour ce design** :

| Fait | Établi | Non établi | Ce que le design en fait |
|------|--------|------------|--------------------------|
| Fil de la boucle des événements | winit exige le fil principal sous macOS, iOS et Android, et permet un autre fil sous Windows, X11 et Wayland par une option (W3) ; ses fenêtres sont `Send + Sync`, mais un appel venu d'un autre fil **bloque** sur macOS et iOS (W4) | ce que `window_handle()` rend hors du fil principal sur macOS et iOS (lot `fenetre-L1` lit le source de winit 0.30.13) | **choix** : la boucle et **tout appel à une fenêtre** sur le fil principal, sur toutes les plateformes, pour une règle unique (§3.6 ; l'autre voie au §11) ; les autres fils passent par la file des demandes ; sous Apple, tout appel de la couche d'affichage se fait sur le fil principal, comme `gpu.md` §3.20 le demande (`MainThreadToken`, P154), la surface y étant prêtée par le fil de présentation (`GpuSurface` est `Send`, amendement 1 de `gpu.md`, ligne 10) |
| Heure des événements de fenêtre | winit 0.30.13 n'en donne aucune ; la demande n° 4562, non fusionnée, la prendrait à la réception sous Windows (W7) | la version qui la fusionnera | **heure de réception** sur un fil qui ne fait rien d'autre (§3.9), dite comme telle (`source = reception`) ; l'heure du système vient des chemins natifs (Windows : entrées brutes ; Apple : GameController ; Linux : noyau par gilrs) ; quand winit donnera l'heure, `input.os_timestamp = auto` la prend (§3.9) |
| Souris brute | winit livre un mouvement « brut, non filtré » (W6) | l'absence d'accélération par plateforme dans winit (lot `entrees-L1` lit le source) | winit d'abord partout ; chemin natif sous Windows (entrées brutes tamponnées, M2) et sous Apple (GameController, A2) ; table des chemins (§3.5) |
| Entrée brute sous Windows | une seule fenêtre par classe d'appareil dans un processus (M1) | l'ordre dans lequel winit inscrit et retire ses classes (lot `win32-pont-L1`) | la frontière de Windows inscrit la souris et le clavier **après** avoir demandé à winit de ne plus écouter les événements d'appareil, puis vérifie son inscription ; une inscription perdue se voit et se refait (§3.9) |
| Manettes par gilrs | trois fils à lui ; sous Windows, une interrogation toutes les 8 ms, même sans manette, qui perd sans compte un appui plus bref que l'interrogation, et l'heure murale (G2, GI10) ; son chemin XInput interroge aussi sur un fil, toutes les 10 ms (G3) ; sous Windows, sa destruction arrête et attend son fil (GI10) | ce qui arrête ses fils sous Linux et macOS (G2 : non lu ; lot `entrees-L3`) | gilrs est le chemin commun de Linux (pile imposée), **lancé seulement là où il sert** : sous Linux ; sous Windows, **en repli seulement** (GameInput absent), tant qu'une manette que XInput ne voit pas est branchée ; sous macOS, seulement si on le force ; dans le repli de Windows, XInput est lu par `rusty-xinput` (G4, sûr), par `t3dd-input-raw`, **juste avant chaque frontière de pas et chaque départ d'image** (§3.9) ; **un seul producteur par genre d'entrée** (§3.9) ; les fils de gilrs sont déclarés (§3.6, écart §13.1) |
| Manettes par GameInput (Windows ; amendement 12, DEC-268) | une API de Microsoft pour toutes les manettes (Xbox, HID par correspondances, PlayStation, Switch Pro, Steam : GI1, GI9), lectures datées par le système, une demi-seconde d'historique par appareil (GI7) ; un répartiteur rend les rappels à notre fil, sa poignée ne signale que du travail à faire (GI8) ; le moteur d'exécution vient de Windows, du redistribuable installé, ou d'une copie livrée à côté du jeu, la plus récente gagnant (GI4) ; aucune crate ne l'enveloppe (GI11) | la base de l'horloge de GameInput (GI7) ; si un appareil au repos produit des lectures ; ce que le moteur de Windows offre d'origine (version, API) ; l'emplacement du redistribuable installé ; l'ordre des méthodes de chaque interface (dans l'en-tête, MIT, pas dans les pages) ; si le seuil analogique du rappel existe en v4 (la page des rappels le montre, la page de référence non) ; **comment la poignée du répartiteur se réarme** (GI12 : non écrit) ; **si un fil du moteur d'exécution exécute encore son code après la dernière interface rendue**, et quels fils il garde quand notre répartiteur est tenu (GI12 : seul son fil de travail par défaut est écrit) ; établi au contraire (GI12) : en v4, les appareils déjà branchés arrivent **après** l'inscription, par le rappel, jamais pendant elle | **chemin des manettes sous Windows dès P2** (DEC-268) : par la frontière de Windows (FW7, FW8), sur `t3dd-input-raw`, en répartition à la main, chaque lecture parcourue dans l'historique, datée par le système, sans aucun réveil quand rien n'arrive (§3.9) ; **repli** (XInput et gilrs, ligne ci-dessus) seulement quand GameInput manque ou refuse l'API v4, et si `input.gamepad.fallback` le permet (§9) |
| Écrans branchés et changés | winit 0.30 n'en signale aucun (W5, W6) ; sous Windows, `WM_DISPLAYCHANGE` ne va qu'aux fenêtres de niveau supérieur, jamais à une fenêtre de messages seulement (M7) ; sous macOS, une notification de l'application, sur le fil principal (A5) | Linux, Android, iOS : aucune notification lue | relecture **sur avis** là où il existe (Windows : la fenêtre cachée de la frontière ; macOS : la notification, par la frontière d'Apple) ; ailleurs, relecture aux événements de la fenêtre qui peuvent la changer, et au réveil après un repos ; **aucun sondage au repos** (§3.8) |
| Rythme sous Apple | lien d'affichage de Metal dès macOS 14 et iOS 17 (A3), donc sur tout le plancher du moteur ; il **donne l'image**, l'échéance de rendu et l'heure d'affichage estimée ; offert par `gpu.md` §3.20 (amendement 1, ligne 11 : `display_link(desc, sink, main)` ; amendement 4, ligne 1 : le délégué réveille le fil de présentation, `link_update` en rend les deux heures) ; une présentation qui vise une heure, employée avec le lien, **provoque une assertion** (A6) | l'effet de `preferredFrameLatency` à 1 contre 2 sur la latence réelle (B2) ; que l'assertion vaille aussi pour une image prise par `nextDrawable` sur une couche qui a un lien, et pour la présentation après une durée minimale (A6 ne le dit pas) | chemin principal ; **aucune heure visée tant qu'un lien sert la surface**, comme la frontière l'impose (`gpu.surface.target_time_with_link`, §3.13) ; le départ tardif se cale sur l'échéance que donne le lien (§3.12) |
| Rythme sous Vulkan | `present_timing` (K1), `present_wait2` (K2), mode FIFO « le plus récent prêt » (K4), changement de mode sans recréer (K3) | les pilotes de bureau qui les offrent (aucune liste lue) | chaîne de repli écrite (§3.5) ; offert par `gpu.md` §3.20 (amendement 1, ligne 13), lu par `vulkan-L4` |
| Rythme sous Windows | objet d'attente de DXGI (M5) ; chaîne d'échange de composition à heure cible et horloge du compositeur sous Windows 11 (M3, M4) | le comportement en plein écran exclusif de l'horloge du compositeur | DXGI à objet d'attente partout ; heure cible par la chaîne de composition là où Windows 11 et WDDM la portent (`gpu.md` §3.20, amendement 1 ligne 12, non vérifiée, `d3d12-L4`) ; horloge du compositeur pour une fenêtre en fenêtré (frontière de Windows) |
| Rythme sous Android | chorégraphe à chronologies dès l'API 33 (D1) | — | chemin principal ; repli au rappel de la cadence (API 29) ; frontière d'Android |
| Blanc de papier | 203 cd/m² comme blanc de référence (H1) | la valeur que chaque système publie (macOS : non lue ; Windows : réglage « luminosité du contenu SDR », non lu) | défaut : valeur du système si elle se lit, sinon 203 (réglage, §9) |
| Fenêtres sous tvOS et visionOS (amendement 2) | `gpu.md` ouvre ces deux systèmes (DEC-252) et y attache sa surface à une vue d'UIKit comme sous iOS ; winit 0.30.13 n'y a aucun chemin, sa 0.31 (en préversion) en a un (W8) | ce que winit 0.31 stable y portera ; le reste de son code pour ces systèmes | winit n'est pas pris sous tvOS ni visionOS ; le module `window` y est **bloqué par son nom**, faute de bibliothèque (écart au §13.1) ; il s'y ouvre par le même code que sous iOS dès qu'une version stable de winit porte ces systèmes |
| L'espace immersif du casque d'Apple (amendement 2) | la couche n'est donnée que par une scène SwiftUI (C1) ; UIKit a un rôle de scène pour un espace immersif, sans moyen écrit d'en tirer la couche (C2) ; un essai rapporté sans réponse d'Apple échoue (C3) | **comment une application écrite en Rust reçoit la couche** | le reste du chemin est écrit (§3.17, « Le casque d'Apple ») et **bloqué par son nom** tant qu'aucune voie n'est établie (écart au §13.1) ; la couche reçue reste dans la frontière Metal de `gpu.md` (§13.6) |

### 3.3 Modules au choix ou socle (DEC-101)

**Trois modules au choix, actifs par défaut** (ligne « fenêtre, entrées, présentation » de la
table de `core.md` §3.2, et ligne « entrées (`input`) ») : chaque crate porte
`[package.metadata.t3dd.module]` avec `active-by-default = true` pour l'hôte « jeu ». Hôtes :
`game`, `editor` ; `tool` seulement pour `input` (un outil peut injecter et rejouer des
entrées sans fenêtre) ; **jamais `server`**. Pourquoi actifs par défaut : un jeu sans fenêtre
ni entrée est l'exception (un serveur dédié), et il les retire. **Un quatrième, `vendor_latency`, est
pris par défaut pour l'hôte « jeu »** (question 2 (a) du §13.4, DEC-251, amendement 1) : l'outil du
fabricant quand le pilote l'offre, notre pilote de rythme sinon ; la ligne de la table de `core.md`
§3.2 est demandée au §13.6.

| Module | Crate | Requiert | Pourquoi à part |
|--------|-------|----------|-----------------|
| `window` | `t3dd_platform` | `input` : la boucle écrit les événements dans les anneaux de `t3dd_input`, dont la crate est donc présente avec elle | un hôte peut lire des entrées injectées et rendre hors écran sans fenêtre (CI, ferme de rendu) |
| `input` | `t3dd_input` | — (`window` facultatif : sans lui, seules les entrées injectées et les manettes existent) | un outil rejoue des entrées sans fenêtre ; un jeu de démonstration n'en prend pas |
| `present` | `t3dd_present` | `gpu` ; `window` pour une fenêtre (sans lui : hors écran seulement, la cadence vient de `frame.output.rate_hz`) | le rythme et la présentation ne servent qu'avec une carte graphique |
| `vendor_latency` | `t3dd_vendor_latency` | `present` | les outils des fabricants ne servent que sur leurs plateformes et leurs cartes ; **pris par défaut pour l'hôte « jeu »** (question 2 (a) (DEC-251, amendement 1)) |
| `xr` | `t3dd_xr` | `gpu`, `present` ; et, par la cible, la réalisation de la carte sous son option Cargo `xr`, que seule cette crate active : `t3dd_gpu_vulkan` (Windows, Linux, Android), `t3dd_gpu_d3d12` (Windows), `t3dd_gpu_metal` (visionOS, et macOS 26 pour le rendu vers un casque), `gpu.md` §3.3 et §3.20 (amendement 2) | ne sert qu'avec un casque ; **éteint par défaut** (DEC-182) ; non choisi, ni OpenXR, ni les services de composition, ni la liaison de la carte ne sont compilés |

| Situation | Ce qui existe |
|-----------|---------------|
| **non choisi** | ni crate dans le binaire, ni commande (`window.*` rend « module absent »), ni réglage, ni fil ; une scène qui nomme un réglage de ces modules le garde tel quel et le dit inconnu (`reglages.md`) |
| **choisi, éteint** | `window` éteint au démarrage : aucune fenêtre, la boucle des événements n'est pas créée, le fil principal reste au conducteur ; `window` éteint en marche : voir ci-dessous (un écart, avec son coût) ; `input` éteint : aucun producteur, aucun anneau, aucun fil à nous, le point d'accroche de la frontière est un pointeur nul (une comparaison par pas) ; `present` éteint : aucun fil de présentation, aucune surface ; essais `window_off_costs_nothing`, `window_off_in_operation_costs_one_parked_thread`, `input_off_costs_nothing`, `present_off_costs_nothing` (aucun fil, aucune allocation, aucun appel au système ; pour `window` éteint en marche, ce que l'écart dit et rien de plus) |
| **choisi, bloqué** (DEC-142) | aucun écran (une session sans affichage) : `window` le dit (`module.blocked { capability: "window.display", reason }`) et s'allume quand un écran apparaît ; aucune manette ni clavier n'est un état normal, pas un blocage ; sous tvOS et visionOS, `window` est bloqué par son nom faute de bibliothèque (`module.blocked { capability: "window.system", reason }`, §3.5, écart au §13.1 ; amendement 2), et `input` n'y sert que les injections et le rejeu, comme pour un hôte sans fenêtre |
| **hôte sans fenêtre** | `window` absent ou éteint ; `input` sert les injections et le rejeu ; `present` sert les surfaces hors écran de `gpu.md` (`SurfaceTarget::Offscreen`) à `frame.output.rate_hz` |

**Allumer et éteindre en marche.** `module.disable window` ferme les fenêtres (leurs surfaces
d'abord, §3.7). **Écart à DEC-101, écrit au §13.1** : le conducteur ne revient pas sur le fil
principal, il reste sur son fil dédié pour toute la vie du processus dès qu'il y est passé. Le
ramener demanderait de sortir de la boucle des événements, ce que winit ne permet pas sous iOS et
le Web (sa boucle ne rend jamais la main) et ne permet ailleurs que par une autre manière de la
faire tourner, puis de passer l'état du conducteur d'un fil à l'autre en marche. **Ce que cela
coûte, exactement** : la pile d'un fil (celui du conducteur, qui existe de toute façon : seul
son fil change) et le fil principal endormi dans la boucle du système, sans fenêtre ; **aucun
réveil de notre code** (aucune demande, aucun sondage, aucun avis tant qu'aucune fenêtre
n'existe) ; ce que le système livre de lui-même à une application sans fenêtre (activation,
mise en veille) n'est pas lu (lot `fenetre-L1`) et se compte dans l'essai
`window_off_in_operation_costs_one_parked_thread` (réveils du fil principal pendant dix
secondes, publiés). Le choix se fait au démarrage : un hôte dont le projet ne prend pas `window`,
ou dont le profil est sans fenêtre, garde le conducteur sur le fil principal, comme en P1 ;
rallumer `window` en marche rouvre une fenêtre sur le fil principal, qui y est resté.

### 3.4 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

Rien n'est supposé : les écrans, leurs cadences, leurs plages, leurs capacités HDR, les
appareils d'entrée, la précision de l'attente se lisent au démarrage et à chaud.

| Fait lu | Très petite machine | Machine de mesure (exemple) | Très grosse machine | Ce que la règle en tire |
|---------|---------------------|------------------------------|---------------------|-------------------------|
| cœurs | un ou deux | 8 + 4 | des dizaines | les fils de ce design dorment (`Sleeping`) : ils ne retirent aucun worker (`ordonnanceur.md` §3.19) ; sur un seul cœur, le fil de présentation et le conducteur se partagent le cœur, leurs réveils restent bornés et mesurés |
| écrans | un seul, 60 Hz | l'écran interne, à cadence variable ; sa plage n'est pas encore relevée (`08-machine-de-reference.md` demande de la relever en P2 : `window.display.list` la donnera) | plusieurs, 240 à 480 Hz, cadences mêlées | une fenêtre suit l'écran qui en porte la plus grande part (§3.8) ; aucun plafond en dur (`frame.md` §3.14) ; à 480 Hz la période est de 2,08 ms, et le démarrage tardif reste une fraction de la période |
| fréquence variable | absente | plage lue sur l'écran | plage large | plafond calculé (§3.12), jamais en dur |
| HDR | absent : SDR | EDR (marge lue) | HDR10 sur plusieurs écrans, pics différents | profil de sortie par fenêtre, choisi par la capacité de **son** écran (§3.13) |
| souris | 125 Hz | selon l'appareil | 8 000 Hz | l'anneau est dimensionné sur `input.max_event_rate_hz` et sa durée ; un débordement se compte et se dit, il ne bloque rien (§3.9) |
| manettes | aucune | quelques-unes | beaucoup, branchées et retirées en marche | table des appareils bornée par `input.devices.max`, refus nommé au-delà |
| GPU | intégré, lent | intégré | plusieurs GPU, écrans branchés à l'autre carte | la surface vit sur l'appareil que `gpu.md` choisit pour l'écran de la fenêtre (§3.6 de `gpu.md`) ; une fenêtre qui passe à un écran d'une autre carte demande une recréation de surface, qui se fait hors de l'image et se dit (§3.8) |
| précision de l'attente | grossière (minuteur du système à plusieurs millisecondes) | mesurée par `frame.md` pour le conducteur (environ un quart de l'attente sous macOS, sans classe posée ; p99 de 9 à 24 ms sous charge) ; pour le fil de présentation, **non mesurée** (B5) | fine | la précision de l'attente **de ce fil** se mesure au démarrage puis en continu ; le départ tardif ne dort que là où elle laisse un gain, sinon l'image part au signal de l'écran (§3.12) ; aucune marge n'est un nombre pris d'une machine |

### 3.5 Table des chemins (DEC-142, DEC-148)

Pour chaque capacité : le chemin pris sur chaque plateforme, le repli, l'état, et ce qui le
force. « Conçu sans être mesuré » veut dire écrit, compilé et vérifié par la CI là où c'est
possible, sans chiffre. « À mesurer ici » veut dire que la machine de mesure le portera et que
le banc nommé le chiffrera : **aucune ligne n'est encore mesurée**. « Non vérifié » renvoie au
lot qui lira la règle. Chaque ligne se lit par `present.path.list` (chemin pris, forcé ou
bloqué, et la raison) et se force par le réglage nommé, sinon par `present.path.force`
(réglage à clé : la clé est le nom de la capacité entre crochets, la valeur un chemin de la
ligne ou `off`). Une ligne qui n'a qu'un chemin par plateforme n'a rien à forcer, et le dit.
**La colonne d'Apple vaut pour les cinq systèmes du plancher** (amendement 2 ; DEC-241, DEC-252,
comme la colonne de Metal de `gpu.md` §3.5) : tvOS et visionOS y prennent le chemin d'iOS là où la
ligne ne dit pas autre chose, **conçus sans être compilés ni mesurés** (aucun appareil, et les deux
bibliothèques standard de Rust de ces cibles ne sont pas installées, `gpu.md` §13.1) ; une fenêtre
n'y existe pas encore (ligne de la boucle, W8) ; chaque appel natif de ce design propre à un système
y est sous la condition de ce système (PA12).

| Capacité demandée | Windows et Xbox | Linux et Android | macOS, iOS, iPadOS, tvOS et visionOS | PlayStation | Autres (Web) | Chemin de repli | État | Forcé par |
|-------------------|-----------------|------------------|--------------------------------------|-------------|--------------|-----------------|------|-----------|
| boucle des événements et fenêtres | winit (Win32) ; Xbox : une réalisation de `WindowBackend` par le kit (§3.20), non vérifiée | winit (X11, Wayland ; Android par `android-activity`) | winit (AppKit, UIKit) ; **tvOS et visionOS : aucun chemin dans winit 0.30.13** (W8) : winit n'y est pas pris, le module `window` y est bloqué par son nom (`module.blocked { capability: "window.system" }`), écart au §13.1, levé par une version stable de winit qui les porte (sa 0.31 en préversion le fait), par le même code que sous iOS | une réalisation de `WindowBackend` par le kit (§3.20) | Web : chemin 2 de l'export, la page (P8b) | aucun : sans fenêtre, hors écran (§3.19) | macOS : à mesurer ici (`bench/latence`) ; le reste conçu sans être mesuré ; tvOS et visionOS : bloqués, écart | un seul chemin par plateforme |
| écrans branchés, retirés, changés `[display_watch]` | avis `WM_DISPLAYCHANGE` à la fenêtre cachée de niveau supérieur de la frontière (M7), sur `t3dd-input-raw` | aucun avis lu : relecture aux événements de la fenêtre et au réveil après un repos ; Android : idem | macOS : notification de l'application (A5), par la frontière d'Apple ; iOS : aucun avis lu, comme Linux | kit | — | relecture aux événements et au réveil, jamais au repos | conçu sans être mesuré ; macOS à mesurer ici (C-5) | un seul chemin par plateforme |
| heure des événements de clavier et de souris `[input_stamp]` | entrées brutes lues sur un fil dédié (`t3dd-input-raw`), datées à la réception par l'horloge monotone ; Xbox : heure de GameInput (kit) | heure de réception sur le fil principal (winit 0.30 n'en donne pas, W7) | GameController : heure de l'événement si la fiche la donne (non vérifié, lot `apple-pont-L1`), sinon réception | kit | Web : heure de l'événement du navigateur (P8b) | heure de réception sur le fil principal | conçu sans être mesuré ; macOS à mesurer ici (B6) | `input.os_timestamp` |
| souris brute, sans accélération `[raw_mouse]` | entrées brutes tamponnées (M2) | winit (`DeviceEvent::MouseMotion`, W6 ; XInput2 sous X11, pointeur relatif sous Wayland, d'après winit : non vérifié) ; Android : capture du pointeur, non vérifiée | GameController (`GCMouse`, A2) ; iPadOS : idem | kit | Web : verrou du pointeur (P8b) | winit (`MouseMotion`) | macOS : à mesurer ici (B6) ; le reste conçu | `input.mouse.path` |
| manettes `[gamepad]` | **GameInput** (API v4, GI1 à GI9 ; DEC-268, amendement 12), par la frontière de Windows (FW7, FW8), sur `t3dd-input-raw` : répartition à la main, le fil réveillé par la seule poignée du répartiteur, chaque lecture parcourue dans l'historique de l'appareil, datée par le système ; toutes les manettes que GameInput voit, Xbox comprises ; Xbox (console) : GameInput (kit) | gilrs (evdev, heure du noyau) ; Android : événements de manette par winit et `android-activity`, non vérifiés (lot `fenetre-L2`) | GameController (`GCController`, gestionnaires sur la file principale, comme la souris) ; gilrs sous macOS seulement s'il est forcé | kit | Web : API Gamepad (P8b) | Windows, **quand GameInput manque ou refuse l'API v4** (pendant P2, vraisemblablement le cas général, §13.1) et que `input.gamepad.fallback = allow` : le repli, XInput par `rusty-xinput` (G4, sûr) lu par `t3dd-input-raw` juste avant chaque frontière de pas et chaque départ d'image, et au repos à `input.pad.rest_poll_ms`, tant qu'une manette XInput est branchée ; **toutes** les manettes à gilrs (Windows.Gaming.Input), XInput se taisant, tant qu'une manette que XInput ne voit pas est branchée, ou quand le retard mesuré du fil rend XInput plus vieux que gilrs (un seul producteur, §3.9) ; avec `block`, les manettes bloquées et dites ; ailleurs : gilrs, ou rien (bloqué, dit) | macOS : à mesurer ici (B6) ; Windows (GameInput et repli) : conçu sans être mesuré, compilé et essayé par la CI de Windows (§12) ; le reste conçu | `input.gamepad.path`, `input.gamepad.fallback` |
| toucher `[touch]` | winit | winit (Wayland, X11 ; Android) | winit (iOS, iPadOS) ; **macOS : absent de winit** (W5), le pavé tactile y est une souris | kit | Web : événements de pointeur (P8b) | — | conçu sans être mesuré | un seul chemin |
| stylet `[pen]` | winit 0.30 ne le porte pas : chemin écrit, les messages de pointeur de Windows (`WM_POINTER*`, genre « stylet », pression, inclinaison) par la frontière de Windows ; **écart en P2** (§13.1), un lot que `interface-de-jeu.md` (P3b) porte (§13.6) | Linux : axes de pression de l'appareil par evdev (L1), le même lot de P3b ; Android : genre d'outil d'un toucher par `android-activity`, non vérifié, même lot | macOS : pression de la tablette sur les événements de souris d'AppKit ; iPadOS : genre « crayon » d'un toucher d'UIKit ; tous deux par la frontière d'Apple, le même lot de P3b | kit | — | toucher ou souris, dit | écrit ; en P2, **bloqué faute de lot**, pas faute de matériel : écart au §13.1 avec son coût | — |
| texte et méthode de saisie `[text]` | winit (`Ime`) | winit sous X11 et Wayland ; Android : **absent de winit** (W5) : chemin écrit, la connexion de saisie de la vue d'Android par `android-activity` (non vérifié), un lot que `interface-de-jeu.md` (P3b) porte (§13.6) | winit sous macOS ; iOS : **absent de winit** (W5) : chemin écrit, la saisie de texte de la vue d'UIKit (protocole de saisie de touches) par la frontière d'Apple, un lot que `interface-de-jeu.md` (P3b) porte (§13.6) | kit | Web : P8b | touches seules, la capacité dite absente | conçu sans être mesuré ; iOS et Android : **écart en P2** (§13.1), le champ de texte de P3b en dépend | un seul chemin |
| horloge de l'écran, signal de rythme `[clock]` | objet d'attente de DXGI (M5) ; fenêtré sous Windows 11 : horloge du compositeur (M4), par la frontière | Vulkan : attente de présentation (K2), heures de présentation (K1) quand lues ; Android : chorégraphe à chronologies (API 33, D1), rappel d'image (API 29) en repli | lien d'affichage de Metal (A3 ; présent sur tout le plancher, macOS 15, iOS et iPadOS 18, DEC-241, tvOS 18 et visionOS 2, DEC-252) ; l'espace immersif de visionOS : l'horloge des services de composition, par la boucle du casque (§3.17) | kit | Web : `requestAnimationFrame` (P8b) | minuteur du fil de présentation à la cadence nominale lue, sans heure visée | Metal : à mesurer ici (B1, B2) ; le reste conçu | `present.path.force[clock]` |
| présenter à une heure visée `[target_time]` | Windows 11 et WDDM 2.0 : chaîne d'échange de composition (M3 ; `gpu.md` §3.20, non vérifiée, `d3d12-L4`) ; sinon aucune : FIFO et objet d'attente | Vulkan : heure cible de `present_timing` (K1) ; Android 17 : idem ; sinon aucune | le lien d'affichage choisit l'instant (A3) ; **aucune heure visée tant qu'un lien sert la surface**, même en pause et même quand il ne sert que de signal (A6 ; `gpu.md` §3.20 demande 2 et P158, amendement 4, ligne 2 : refus `gpu.surface.target_time_with_link`) ; la présentation à une heure de Metal ne sert donc que sur une surface **sans lien** (`[clock]` forcé à `timer`, ou lien refusé à la création, §3.6) | kit | — | aucune heure : présentation à la prochaine synchronisation | conçu sans être mesuré ; Metal à mesurer ici (B2) | `present.path.force[target_time]` |
| heure d'affichage rapportée `[presented_time]` | statistiques d'images de DXGI (`gpu.md` §3.20) | heures passées de `present_timing` ; sinon fin de l'attente de présentation (dite estimée) | heure de présentation du drawable (`presentedTime`), lue sur les images gardées après leur présentation, à `acquire`, `link_update` ou `present`, donc une image plus tard au moins (`gpu.md` P149, amendement 5, ligne 13) ; une image lâchée par la borne de la garde, ou toutes avec `gpu.metal.presented_times = estimate`, dites `Estimated` | kit | — | fin de l'appel de présentation plus la période nominale, **dite estimée** dans chaque marqueur | Metal : à mesurer ici (C-7) ; le reste conçu | `gpu.metal.presented_times` (Metal) ; ailleurs un seul chemin par API |
| mode de présentation `[mode]` | `fifo` (intervalle 1) ; `immediate` (intervalle 0 et déchirure permise, S6) ; pas de `mailbox` dans DXGI : le modèle à bascule avec abandon en fenêtré en tient lieu (non vérifié) | Vulkan : FIFO, FIFO « le plus récent prêt » (K4), MAILBOX, IMMEDIATE, selon le pilote ; changement sans recréer si K3 est lue | synchronisation de la couche active (`fifo`), coupée en plein écran (`immediate`, macOS seulement) ; pas de `mailbox` | kit | — | `fifo` | conçu sans être mesuré ; Metal à mesurer ici (B2) | `present.mode` |
| fréquence variable `[vrr]` | déchirure permise et intervalle 0 en fenêtré comme en plein écran (S6) | Vulkan : genre de rafraîchissement lu par `present_timing` (K1) ; Wayland : selon le compositeur, non vérifié | ProMotion et écrans à plage : plage lue sur l'écran (A1), plage demandée au lien (A3) ; Adaptive-Sync d'un écran externe : en plein écran (étude S19, 2021, non relu) | kit | — | cadence fixe, pas de rendu entier de la cadence de l'écran | conçu sans être mesuré ; macOS (ProMotion) à mesurer ici (C-6) | `present.vrr.mode` |
| borne des images en vol `[in_flight]` | latence maximale de DXGI et objet d'attente ; compteurs GPU (`gpu.md`) | attente de la présentation N − k (K2) ; compteurs GPU | `preferredFrameLatency` du lien et taille du pool d'images (`present.layer_images`, règle k + 1, A7) ; compteurs GPU | kit | — | compteurs GPU seuls | Metal : à mesurer ici (B1) | `present.images_in_flight` |
| profil de sortie HDR `[hdr]` | espaces de couleur de DXGI, luminances de l'écran (`gpu.md` §3.20, demande 3 acceptée) | Vulkan : espaces de la chaîne et métadonnées (`gpu.md`) ; Wayland : gestion des couleurs par le pilote, non vérifiée | EDR : marge lue sur l'écran (A1, sûre), contenu étendu de la couche et son espace de couleur (`gpu.md` amendement 5, ligne 14 ; HDR10 et HLG bloqués d'ici le lot qui code la lecture de P191, `metal-pont-L1` seconde partie, `gpu.path_blocked`) ; iOS : marge non lue | kit | — | SDR, dit | macOS : vérifié à l'écran par `examples/p2-fenetre` ; le reste conçu | `present.hdr.profile` |
| caméra relue à l'exécution par la carte `[gpu_latch]` | règle de visibilité d'une écriture du processeur après la soumission : non lue (lot `presentation-L4`) | idem (Vulkan) | idem (Metal, mémoire partagée) | kit | — | caméra relue **juste avant la soumission** (§3.11) | écrit ; pris seulement quand son lot a lu la règle de son API | `present.late_latch.mode` |
| reprojection de rotation `[reprojection]` | passe finale composée (`gpu.md`, chemin `compose`) | idem | idem | kit | — | aucune (éteinte par défaut, T-LAT-14) | écrit, éteint ; B3 | `present.reprojection.mode` |
| outils de faible latence des fabricants `[vendor_latency]` | Direct3D 12 : bibliothèques des fabricants chargées au lancement (Reflex, Anti-Lag 2, XeLL ; DEC-156) ; Vulkan : `VK_NV_low_latency2`, `VK_AMD_anti_lag` | Vulkan : idem ; Android : aucun connu | aucun | kit | — | notre pilote de rythme (`engine`) | conçu sans être mesuré | `vendor_latency.mode` |
| attente précise du fil de présentation `[precise_wait]` | minuteur à haute résolution réveillable, par la frontière (dossier de `frame.md` §10), pris si B1 sous Windows le demande ; sinon le sémaphore de la bibliothèque standard (`park`), sans fil d'aide : le fil de présentation ne crée ni ne partage les fils d'aide de `frame.md` ; la règle 2 du §3.12 fait partir l'image au signal si sa précision ne laisse pas de gain | futex à échéance absolue (`rustix`, sûr) | sémaphore de la bibliothèque standard (`park`) | kit | — | `park` | macOS : à mesurer ici (B5) ; le reste conçu | `present.wait.method` |
| réglages système d'accessibilité `[accessibility]` (faits `platform.a11y.*`) | paramètres du système (frontière de Windows), relus sur l'avis `WM_SETTINGCHANGE` de sa fenêtre cachée | Linux : portail de réglages du bureau (par D-Bus), chemin écrit, un lot que `interface-de-jeu.md` (P3b) porte (§13.6) : **écart en P2** ; Android : réglages d'accessibilité du système par `android-activity` (non vérifié), même lot de P3b, même écart | macOS : réglages de l'espace de travail, par la frontière d'Apple, relus sur leur notification ; iOS : fonctions d'accessibilité d'UIKit (mouvement réduit, contraste, taille du texte), sûreté non vérifiée, lot `fenetre-L2` | kit | Web : requêtes de média (P8b) | faits absents, avec leur raison ; valeurs du projet | conçu sans être mesuré | — |
| zones sûres `[safe_area]` | sans objet sur un écran de bureau | Android : le rectangle du contenu que donne `android-activity` (non vérifié qu'il couvre l'encoche), lot `fenetre-L2` | iOS et iPadOS : les marges sûres de la vue d'UIKit ; Mac à encoche : les marges sûres de l'écran d'AppKit ; toutes deux lues sur le fil principal, sûreté non vérifiée, lot `fenetre-L2` | kit | — | zone entière, dite | écrit ; pris quand son lot a lu la règle ; d'ici là, zone entière dite | — |
| barrière de présentation d'une grappe `[present_barrier]` (T-PV-4, T-PV-5) | extension des fabricants, non lue | `VK_NV_present_barrier`, non lue | aucune connue | kit | — | aucune : retard affiché (T-PV-4) | écrit et bloqué sans le matériel ; P9c | — |
| casque `[xr]` | OpenXR (X1), la session par la frontière Direct3D 12 ou Vulkan de `gpu.md` (F33) | OpenXR (Linux, Android), la session par la frontière Vulkan de `gpu.md` (F33) | **visionOS** (et macOS 26, rendu d'un Mac vers un casque) : les services de composition d'Apple, leurs images et leur boucle par la frontière Metal de `gpu.md` (F34), la couche reçue d'une scène dont la voie n'est pas établie (C1 à C3, §3.17) ; macOS avant 26, iOS, iPadOS, tvOS : aucun casque, bloqué par son nom | kit | Web : WebXR, décidé en P8b | aucun | écrit et bloqué : sans casque ; **carte par carte**, tant que la liste du verrou de la frontière de la carte ouverte n'est pas vide (`gpu.md` §3.20, point 6 ; une carte ne s'ouvre jamais par la lecture d'une autre) ; sous visionOS, aussi tant que la voie de la couche n'est pas établie (écart au §13.1) | le module `xr` |

### 3.6 Les fils : qui reçoit, qui présente, qui parle au système de fenêtres

**Le fil principal va à la boucle des événements, sur toutes les plateformes, par choix.**
winit exige le fil principal sous macOS, iOS et Android, et le permet ailleurs par une option
(W3) ; sous macOS et iOS, tout appel à une fenêtre venu d'un autre fil s'y exécute en bloquant
l'appelant (W4). Le design prend une règle unique, la même sur chaque plateforme : **seul le fil
principal parle au système de fenêtres** ; les autres fils envoient des demandes par une file.
Dès que le module `window` est présent, la façade crée le conducteur sur un fil dédié
(`frame.md` §3.5 le recommande ; amendement demandé pour qu'il le dise, §13.6) et donne le fil
principal à la boucle (demande à `core.md`, §13.6). La boucle sur un autre fil, là où winit le
permet, est écartée au §11 avec son coût.

| Fil | Créé par | Rôle et occupation (`ordonnanceur.md` §3.11, §3.19) | Classe | Plateformes | Ce qu'il fait | Au repos |
|-----|----------|------------------------------------------------------|--------|-------------|---------------|----------|
| `t3dd-window` (le fil principal) | le système ; attaché par le module `window` | `Main`, `Sleeping` | `window.pump_class` (`critical`) | toutes (Android : le fil d'`android_main`) | la boucle de winit : reçoit et date chaque événement, l'écrit dans son anneau ; applique les demandes de fenêtre ; relit les écrans sur avis ou sur événement ; **sous Apple, aussi** : les gestionnaires de GameController, le délégué du lien d'affichage que le système y appelle (code de la frontière Metal, aucun code de ce design : un dépôt dans le puits par `force_push`, qui remplace et lâche l'image d'avant si elle y attendait, puis l'`unpark` du fil de présentation, `gpu.md` §3.20 demande 2, amendements 4, ligne 1, et 8, ligne 1 ; P189 ; amendement 4 de ce design), les appels de la couche sur la surface que le fil de présentation lui prête (création et pose du lien, taille, destruction : `MainThreadToken`, `gpu.md` P154), les réglages du lien par son `DisplayLinkControl`, **sans prêt** (pause, reprise, latence, plage ; appliqués par `crates/t3dd_present/src/source/display_link.rs` de `presentation-L2`, appelé par `handoff.rs`, §3.6), les observateurs des écrans et de l'accessibilité ; **n'exécute aucune tâche du moteur** (sa boîte de réception reste vide). Ce partage retarde la réception d'un événement qui arrive pendant l'un de ces travaux : B6 publie le temps passé par genre de travail sur ce fil et l'écart qu'il ajoute à l'heure de réception | dort dans la boucle du système |
| `t3dd-conductor` | `spawn_dedicated`, puis attaché | `Conductor`, `Sleeping` (`frame.md` §3.5) | `critical` (`frame.md`) | toutes, dès que `window` est présent | celui de `frame.md` | son attente (`ConductorWaiter`) |
| `t3dd-present-<n>` | `spawn_dedicated`, un par sortie qui a une surface (fenêtre, hors écran ; la sortie d'un casque est servie par `t3dd-xr-frame`, ci-dessous, amendement 2) | `Service`, `Sleeping` | `present.thread_class` (`critical`) | toutes | possède la `GpuSurface` (la prête au fil principal sous Apple pour les appels de la couche, et la reprend) ; attend le signal de l'écran, borné (sous Apple, le délégué du lien le réveille par `unpark`, et chaque `park` de ce fil relit le puits par `link_update`, ci-dessous) ; calcule le départ de l'image ; appelle le sommeil de l'outil du fabricant quand il sert (`gpu.md` F31, refusé sur un worker de frame : ce fil est celui que `presentation.md` choisit, amendement 1 de `gpu.md` ligne 15) ; publie l'heure de son prochain départ (un mot atomique, que lit le fil des entrées brutes pour caler sa lecture de XInput en repli, ou de GameInput quand un seuil de réveil est posé (pas par défaut) ou que sa poignée est déclarée bloquée, §3.9) ; réveille le conducteur ; reçoit « image soumise », acquiert, présente, lit les heures d'affichage, écrit les marqueurs ; recrée la surface hors de l'image | attend son signal ou son réveil, borné ; signal en pause au repos : aucun réveil |
| `t3dd-input-pad` | `spawn_dedicated`, **seulement quand gilrs sert** (Linux ; Windows, en repli seulement, tant qu'une manette que XInput ne voit pas est branchée ; macOS s'il est forcé) | `Peripheral { clock: false }`, `Sleeping` | `task.dedicated_class.peripheral` (`ordonnanceur.md`) | Linux ; Windows et macOS à la demande | possède l'objet de gilrs ; attend son événement suivant (borné par `input.pad.idle_wait_ms`, qui ne sert qu'à lire son jeton d'arrêt), le date, l'écrit dans son anneau | attend dans gilrs ; un réveil par `input.pad.idle_wait_ms` (table des réveils au repos, §6) |
| `t3dd-input-raw` | `spawn_dedicated` | `Peripheral { clock: false }`, `Sleeping` | `task.dedicated_class.peripheral` | Windows | la boucle de messages d'une **fenêtre cachée de niveau supérieur** (une fenêtre de messages seulement ne reçoit pas les messages diffusés, M7) : inscrite aux entrées brutes de la souris et du clavier, lues par lots (M2), datées, écrites ; reçoit `WM_DISPLAYCHANGE` et `WM_SETTINGCHANGE` (écrans et accessibilité) et l'avis d'arrivée d'un appareil de jeu ; **seul lecteur de GameInput** (amendement 12) : il charge son moteur d'exécution, prend son répartiteur et attend sa poignée avec ses messages ; réveillé par elle seulement, il exécute les rappels de GameInput sur lui-même, parcourt les lectures neuves de chaque manette et les écrit, datées par le système ; **en repli seulement** (GameInput absent), **seul lecteur de XInput** : tant qu'une manette XInput est branchée, il la lit juste avant chaque frontière de pas et chaque départ d'image (sa boucle attend ses messages avec un délai qui tombe à la lecture suivante), et au repos toutes les `input.pad.rest_poll_ms` ; **lancé dès que `window` est présent sous Windows**, et, sans `window`, seulement si le chemin des manettes est **nommé** (`native`, `xinput` ou `gilrs`) : sans fenêtre, `auto` vaut `off`, si bien qu'un serveur dédié ne charge ni GameInput ni fil (amendement 12, point 17 ; §3.19) ; même quand le chemin natif de la souris n'est pas pris (`input.mouse.path = winit` : il ne s'inscrit alors pas aux entrées brutes et ne reçoit que les avis) ; `input` éteint : le fil n'existe pas, et `window` relit écrans et accessibilité aux événements de la fenêtre et au réveil, comme sous Linux (§3.8) | dort dans la boucle de messages et la poignée de GameInput ; avec GameInput, aucun réveil sans lecture neuve ; en repli, ceux de XInput, s'il y a une manette (§6) |
| `t3dd-android-vsync` | `spawn_dedicated` | `Peripheral { clock: true }`, `Sleeping` | `task.dedicated_class.peripheral_clock` (`critical`) | Android | prépare son `Looper` du NDK, y reçoit les rappels du chorégraphe (D1), recopie la chronologie choisie dans la case du fil de présentation et le réveille | dort dans son `Looper` ; aucun rappel posé au repos |
| `t3dd-xr-frame` | `spawn_dedicated`, à la création d'une session de casque | `Peripheral { clock: true }`, `Sleeping` | `task.dedicated_class.peripheral_clock` | là où un runtime OpenXR sert ; sous visionOS (et macOS 26), les services de composition (§3.17) | **le fil de présentation de la sortie du casque** (amendement 2) : il charge le chargeur, crée l'instance et la session (`create_xr_session` de `gpu.md`, ou `create_compositor_session` sous visionOS), qui ne quittent jamais ce fil, avec l'attente d'image, le flot (`XrFrameGate`) ou la boucle de la couche (`CompositorFrameGate`) et la surface du runtime ; attend le signal d'image du runtime, en fait la source d'horloge `XrRuntime` de `frame.md`, relit la pose prédite, commence l'image, acquiert, présente, finit l'image ; refait un appel refusé par `gpu.queue_busy` jusqu'à sa borne (§3.17) | attend le runtime ; le module `xr` éteint : le fil n'existe pas |

**Les fils qui ne sont pas les nôtres**, listés pour le rapport de chantier comme `gpu.md` §5
liste ceux des pilotes : les fils `gilrs` de la bibliothèque de manettes (macOS : la boucle de
l'IOHIDManager ; Windows, en repli seulement : l'interrogation toutes les 8 ms ; Linux : le branchement), d'après
son source (G2, GI10), **seulement là et tant que gilrs est lancé** — **un écart à la règle « les
bibliothèques tierces utilisent l'ordonnanceur du moteur »**, déclaré au §13.1 avec ce qui le
réduit (gilrs lancé à la demande, les chemins natifs sous Windows et Apple) ; ceux du moteur
d'exécution de GameInput (amendement 12) : **aucun pour ses rappels**, que le répartiteur rend à
`t3dd-input-raw` (GI8), et ceux qu'il garde pour lui-même, que la documentation ne dit pas (GI12 :
seul son fil de travail par défaut, de priorité au-dessus de la normale, est écrit ; il n'exécute pas
nos rappels tant que notre répartiteur est tenu, et GameInput y revient quand le répartiteur est
rendu) : le lot `entrees-gameinput` les compte sur la CI de Windows (`task.thread.list`, fils vus),
sans en faire un fil caché ; comme la bibliothèque n'est jamais déchargée avant la fin du processus
(§10, invariant 1), ces fils peuvent rester après l'arrêt d'`input` ; **un écart à la même règle que
les fils de gilrs, déclaré au §13.1** ; l'aide `GameInputRawInputProxy.exe` ne sert que le clavier et la souris (GI4), que ce
design ne demande jamais à GameInput ; les fils des
runtimes OpenXR et des services de composition ; ceux du système (libdispatch sous Apple, le
compositeur).

**Les rappels du système et le fil où ils tombent.** Les gestionnaires de GameController sont
posés avec la **file principale** du système comme file de rappel (le défaut de l'API,
non vérifié mot à mot, lot `apple-pont-L1`) : ils tombent donc sur `t3dd-window`, et aucun fil de
plus n'est créé. Le lien d'affichage de Metal est créé par `gpu.md` sur la couche de la surface
et posé sur la boucle du fil principal, dans les modes communs (`gpu.md` §3.20, demande 2
acceptée), pour être servi aussi pendant un redimensionnement à la souris ; il livre chaque mise à
jour par un **délégué** de la frontière (pas par un bloc : `gpu.md` amendement 3, ligne 1) ; le
choix d'une boucle sur le fil de présentation est écarté au §11.

**Le réveil du fil de présentation par le lien, sous Apple** (`gpu.md` §3.20 demande 2, « Le
réveil du fil de présentation », §4, amendement 4, ligne 1 ; P156, P189 ; la demande de ce
design, **tenue**). Ce qui suit est propre à Metal : ailleurs il n'y a pas de lien, et le signal
vient de la source de la plateforme (table des chemins, ligne `[clock]` : objet d'attente de
DXGI, attente de présentation de Vulkan, chorégraphe recopié par `t3dd-android-vsync`, minuteur
de repli), chacune avec sa règle au §3.12 et son lot (`presentation-L2`).
- **Ce que ce design donne à `display_link`** : un `DisplayLinkSink { wake }`, le type de
  `gpu.md` §4, qui ne porte que la poignée `std::thread::Thread` du fil de présentation de la
  sortie. Ce fil existe avant sa surface (le cycle de vie du §3.7 : « demande de surface au fil de
  présentation ») ; sa demande de création, poussée dans la file des demandes, porte cette
  poignée (`PresentHandle::link_sink`, §4 ; une copie de la poignée, hors de l'image), et le fil
  principal la passe à `display_link(desc, sink, main)` à la création. Un fil de présentation
  neuf (rechargement de `present`, réouverture après une perte de la carte, §3.7) crée une
  surface neuve, donc un lien neuf, avec sa poignée à lui : aucun lien ne réveille un fil fini
  (s'il en restait un, le réveil s'y perd sans effet, P156).
- **Ce que le réveil a le droit de faire** : rien qui soit à nous. Le délégué, code de la
  frontière, fait (1) `force_push` de l'image et de ses deux heures dans le puits (une
  `ArrayQueue` d'une place, partagée avec la surface, `gpu.md` amendement 8, ligne 1 ; amendement 4
  de ce design) : **l'image la plus récente gagne**, et, si la place était prise, l'image d'avant,
  dont l'échéance est passée, est lâchée sans présentation et comptée (`link_replaced`), puis (2)
  `unpark` du fil de la poignée. **Aucun code de ce design ne tourne
  sur le fil principal à chaque image** : ni allocation, ni verrou, ni attente ne peuvent donc
  venir d'ici (sous Apple, `unpark` est un échange atomique, et un signal du sémaphore de
  `libdispatch` si le fil dort, sans allocation ni verrou : code source de la bibliothèque
  standard lu par `gpu.md`, un fait du code, pas un contrat ; essai
  `display_link_delegate_allocates_nothing`, réveil compris, à `metal-pont-L1`).
- **Comment l'image et ses deux heures arrivent** : le fil de présentation appelle
  `GpuSurface::link_update()`, qui fait un `pop` du puits, garde l'image de la mise à jour, **tenue**
  dans la surface, et rend `LinkUpdate { render_deadline, target_display }` (l'échéance de rendu,
  `targetTimestamp`, et l'heure d'affichage estimée, `targetPresentationTimestamp`, ramenées à
  l'horloge monotone ; leur base de temps : non vérifiée, `gpu.md`, lot `metal-L1`). La source de
  rythme du lien (`src/source/display_link.rs`, `presentation-L2`) en fait le `DisplaySignal` de
  l'image (§4) : V = `target_display`, E = `render_deadline` (§3.12) ; `acquire` rend ensuite
  l'image tenue, sans attente (§3.13). Une image tenue que remplace une mise à jour plus récente
  est lâchée sans présentation et comptée par la surface (P157, non vérifiée).
- **L'entrelacement « regarder puis dormir »**, qui prouve qu'aucun réveil ne se perd de ce côté.
  Sous Apple, **toutes les attentes que ce design fait sur le fil de présentation** sont des
  `park_timeout` (le seul moyen que `present.wait.method` offre sous Apple, §9 : `park`). Deux
  appels du système y attendent autrement : l'acquisition bornée de la voie « le lien ne sert que
  de signal » (`acquire(timeout)`, §3.13) et l'appel `present` lui-même (table des attentes,
  §3.13). Ce sont des appels de Metal, qui ne passent pas par `park` : ils ne prennent pas le
  jeton du fil (seul `park` le prend, U1). Un `unpark` fait pendant l'un d'eux laisse son jeton,
  et le `park_timeout` suivant revient tout de suite, puis (a) relit : rien ne se perd, au plus la
  durée de l'appel. La boucle de son attente est : (a) `link_update()` ; (b) ses autres sources (l'anneau des avis « image soumise », la
  case de prêt, les demandes, l'arrêt), dont chaque écrivain fait lui aussi `unpark` après son
  écriture ; (c) `park_timeout` jusqu'à la borne du moment ; puis de nouveau (a). Si (1)(2)
  tombent entre (a) et (c), le jeton posé par (2) fait revenir (c) tout de suite ; s'ils tombent
  pendant (c), (2) le réveille ; s'ils tombent avant (a), (a) voit l'image (U1 : « `unpark` suivi
  de `park` fait revenir le second appel tout de suite » ; « `unpark` se synchronise avec
  `park` » : ce que (1) a écrit est vu après (c)). Un retour fallacieux ne coûte qu'un tour. **Les
  deux règles que ce design tient** (U1 : un jeton peut être pris par un autre `park` du même
  fil) : chaque `park` du fil, **l'attente précise du départ comprise** (§3.12), est suivi d'une
  relecture du puits avant toute autre attente ; et **aucun autre `park` ne se fait sur ce fil** :
  ni canal de la bibliothèque standard attendu, ni verrou (il n'y en a aucun sur ce fil, §3.13).
  Une mise à jour lue pendant l'attente précise remplace celle qui attendait son départ (son
  image tenue, l'ancienne lâchée et comptée par la surface) et le départ se recalcule sur ses
  heures. **Pendant un prêt** (création, taille, échelle), la surface est sur le fil principal et
  le puits ne se lit pas : chaque mise à jour qui arrive remplace celle qui attendait dans sa place
  (la plus récente gagne ; l'ancienne est lâchée sur le fil principal et comptée, `link_replaced`,
  P157 ; amendement 4), et le retour de la surface, qui fait lui aussi `unpark`, ramène le
  fil en (a), qui la lit : rien ne se perd sans être compté. Essai de ce côté :
  `present_thread_rereads_the_link_after_every_park` (§12).
- **Ce que paie une image** : sur le fil principal, le corps du délégué (un `force_push`, une
  comparaison-échange, et, place prise, la libération de l'image remplacée ; un échange atomique, et
  un signal du sémaphore quand le fil de présentation dort, ce qui est le cas ordinaire) ; sur le
  fil de présentation, un réveil et un `pop` par tour de boucle ; aucune allocation, aucun verrou
  (le même coût que le canal d'avant, amendement 4). Non mesuré : le retard du réveil et sa régularité sont relevés par B2
  (`bench/modes-de-presentation`) et `bench/pacing`. Comparé à un fil qui attendrait sur un canal
  borné à la place du puits (`recv_timeout`) : le verrou du canal pris à chaque image sur le fil principal, et une
  seule source attendue ; écarté par `gpu.md` (amendement 4, ligne 1), et ce design s'y tient.

**Sous Apple, la surface se prête au fil principal** (`gpu.md` §3.20 : tout appel de la couche,
sa création, sa taille, son échelle et le lien d'affichage, prend le `MainThreadToken`, voie
prudente tant que `metal-L1` n'a pas lu lesquels l'exigent vraiment ; hors du fil principal, la
frontière refuse par son nom, `gpu.not_main_thread`, refus que le prêt ne fait jamais naître :
essai `apple_surface_loan_round_trip`).

Le fil de présentation possède la `GpuSurface` (`Send`, pas `Sync`) ; pour un appel de la couche,
il la **déplace** dans la case de prêt de sa fenêtre et envoie la demande au fil principal par
la file des demandes ; le fil principal fait l'appel avec son jeton, puis remet la surface dans
la case de retour et réveille le fil de présentation. Pendant le prêt, le fil de présentation
n'attend pas le fil principal (il reprend sa boucle bornée) et ne touche plus à la surface : la
possession le prouve. **Un prêt ne jette aucune image rendue** : l'avis « image soumise » qui
arrive pendant le prêt **reste dans l'anneau** (il compte dans la borne des images en vol, §3.12),
et l'image est présentée au retour de la surface, en retard d'un aller-retour, comptée
`present.loan_delayed` et non perdue. Seule exception : un changement de **taille** de la couche
sur le chemin `copy`, qui demande une image de sortie à la taille de la couche (`gpu.md` §3.20,
A12) : l'image rendue à l'ancienne taille n'y entre pas, et elle se compte `Lost(Recreating)` ;
sur le chemin `compose`, la passe finale la met à la nouvelle taille, et elle est présentée. Une
**image de la couche** prise avant le changement (tenue, ou donnée par le lien) et dont la taille ou
le format ne correspondent plus est lâchée par `present`, jamais tenue ni copiée
(`gpu.surface.image_stale`, `gpu.md` amendement 5, ligne 15 ; P84, P150) : ce design en prend une
autre et présente l'image rendue sur le chemin `compose` ; une seule reprise par tour (le fil
possède la surface : aucun changement de taille ne vient entre la reprise et la présentation) ;
sans lien, par une acquisition bornée, dans le même tour ; avec le lien, à sa mise à jour suivante,
une période plus tard ; sur `copy`, l'image rendue se compte `Lost(Recreating)` comme ci-dessus.
Essai `stale_layer_image_is_replaced_once` (§12).

**Quand un prêt arrive** : à la création de la surface, à chaque changement de taille ou
d'échelle, et à la destruction ; **jamais pour régler le lien d'affichage** (pause, reprise,
latence k, plage) : ces réglages passent par le **`DisplayLinkControl`** que rend
`display_link(desc, sink, main)` (`gpu.md` §3.20 demande 2, §4, amendement 3, ligne 1 : la demande
de ce design, **tenue**), sans la surface. Ses règles, que ce design suit :
- **le fil** : `set_paused`, `set_latency`, `set_rate_range` se font **sur le fil principal**, avec
  le `MainThreadToken` (`gpu.not_main_thread` ailleurs). Le contrôle (`Send + Sync`) est rangé dans
  la case de la fenêtre, côté fil principal ; le fil de présentation qui veut un réglage pousse une
  demande dans la file des demandes, sans attendre, et le fil principal l'applique au tour suivant.
  **Qui l'écrit** : **tout ce qui touche au lien est à `presentation-L2`**, dans
  `crates/t3dd_present/src/source/display_link.rs` : sa pose à la création de la surface, la
  décision et l'envoi des réglages, et leur application sur le fil principal, avec le jeton ;
  `presentation-L1` ne pose aucun lien (sa seule source de rythme est le minuteur, `Timer`). Le
  fil principal atteint ce code par `crates/t3dd_present/src/handoff.rs` (`presentation-L1`), que
  la boucle appelle à chaque lot de demandes (`PumpHost::take_requests`, §4) et qui applique les
  prêts : `presentation-L2` y inscrit son traitement des demandes du lien et sa pose du lien par
  **une ligne d'enregistrement** dans `src/module.rs`, l'exception de partage du §14 ;
- **ce qui se règle, et quand** : la **pause** quand le conducteur a mis l'étage **au repos**
  (`OutputStage::rest(true)`, un refus faute de neuf ; §3.12, « Le repos de l'étage », amendement 11)
  sans demande datée en attente, ou quand la fenêtre est occultée, cachée ou réduite, ou en veille ;
  la **reprise** quand le conducteur l'en sort (`rest(false)`, au premier neuf, quel qu'il soit), à
  une demande datée en attente, ou à l'exposition. Le fil principal applique **l'état voulu le plus
  récent** (le mot d'état de l'étage), jamais une suite de bascules ; la **latence** à
  chaque bascule de k (§3.12) ; la **plage** à chaque changement de plafond (`present.cap_hz`,
  `present.vrr.mode`) ou d'écran (§3.8) ;
- **les bornes** : la latence n'admet que **1 ou 2 images** (`APPLE_LINK_LATENCY_FRAMES`, constante
  imposée par l'API, `gpu.md` §9) : c'est exactement k, que `present.images_in_flight` borne déjà à
  1 ou 2 (constante « nombre maximal d'images en vol », §9) ; une plage dont une valeur n'est pas
  finie et positive, ou dont le minimum dépasse le maximum, ou dont la préférée sort de la plage, est
  refusée (`gpu.surface.link_out_of_bounds`) : ce design la bâtit du haut de la plage lue de l'écran
  (§3.8) et du plafond, et ne la pose qu'après ce contrôle ;
- **la fin** : un second `display_link` finit le premier : ce design ne l'appelle **qu'une fois
  par surface**, à sa création, et seulement quand la ligne `[clock]` prend le lien ;
  `recreate` comme `resize_layer` ne touchent pas le lien (le contrôle reste valide) ;
- **chaque refus, et ce qui suit** (tous comptés dans `present.status`, compte
  `link_setting_refused`, par code, et dits au journal) :
  - `gpu.surface.link_ended` (un réglage arrivé après la fin de sa surface, une course permise
    avec la destruction) : la demande est jetée ; rien d'autre, la surface n'existant plus ;
  - `gpu.surface.link_out_of_bounds` **en marche** (une plage bâtie d'un écran qui donne une
    valeur non finie, ou une latence hors de 1 ou 2 : un défaut, puisque ce design contrôle avant
    de poser) : le lien **garde la valeur d'avant**, et c'est dit (`present.status` : la valeur
    voulue et la valeur gardée) ; le plafond reste tenu par notre pilote, qui choisit la cadence
    visée (§3.12) : seul le choix de l'instant par le système en souffre ;
  - un **refus de `display_link` à la création** (quel qu'en soit le code, dont
    `gpu.surface.target_time_with_link` tant qu'une présentation à une heure attend : le lien et la
    présentation à une heure s'excluent, `gpu.md` amendement 5, ligne 15 ; ce design n'appelant
    `display_link` qu'à la création, avant toute présentation, ce code n'y vient pas) : la surface reste
    **sans lien**, la sortie prend la source de repli `Timer` de la ligne `[clock]`, l'image
    s'acquiert bornée (§3.13), et la présentation à une heure redevient permise (aucun lien ne
    sert, §3.13) ; dit par `present.path.list` (`clock: timer (link_refused: <code>)`) et
    `present.mode_changed` ;
  - une **file des demandes pleine** (`window.request_capacity`) au moment d'un réglage : le fil
    de présentation garde la dernière valeur voulue de chaque réglage (pause, latence, plage : une
    case chacun, la plus récente l'emporte) et réessaie à son tour de boucle suivant, compté
    (`link_setting_retried`) ; d'ici là, un lien qui devait se mettre en pause tourne encore et
    réveille le fil de présentation, ce qui fait justement revenir le réessai dans la période
    suivante.
Coût : un message au lien par réglage, rien par image ; un prêt de la surface (un aller-retour
entre deux fils) seulement à la création, au redimensionnement et à la destruction, jamais en jeu à
taille fixe ; non mesuré, B2 le chiffre.

**Où vit la couche, sous AppKit** (`gpu.md` §3.20, amendement 2, ligne 17 ; P170). Ce design donne à
`create_surface` la vue de contenu de la fenêtre de winit, et **ne pose rien sur elle**. La frontière
Metal crée **sa propre vue fille**, au cadre de la vue reçue, qui héberge la couche, et l'ajoute
**sous toutes les sous-vues déjà là** : la vue reçue n'est jamais modifiée, une vue qui a des
sous-vues n'est pas refusée, et un clic sur la zone de la vue fille remonte à la vue reçue, donc aux
événements que winit lit (§3.9). `resize_layer` repose le cadre de la vue fille et la taille de la
couche, sur le fil principal, à chaque changement de taille ou d'échelle (rien par image) ; la vue
fille est retirée à la destruction de la surface, sur le fil principal, avant que ce fil lâche la
fenêtre (§3.7). Sous UIKit, la couche est une sous-couche de la couche de la vue, reposée de même.
**La vue que donne winit 0.30.13** : son code, lu le 2026-11-28, pose `setWantsLayer(true)` sur la vue
de contenu (`window_delegate.rs`) et ne lui donne aucune couche à lui (`view.rs` n'a aucun appel de
couche) : c'est une vue **adossée** à une couche, pas une vue qui en **héberge** une, ce qui est le cas
que la vue fille couvre ; le reste du code de winit n'est pas relu (non vérifié), et l'essai
`metal_child_view_hosts_the_layer_on_winit_view` le vérifie sur la vraie vue (§12, lot
`presentation-L1`). **La limite que `gpu.md` laisse au mainteneur** (sa question 11) : une vue qui
héberge déjà une couche posée par son propriétaire ne doit pas recevoir de sous-vue, et rien ne la
reconnaît ; d'ici sa réponse, la limite est acceptée (son option (a)). Pour ce design, cela veut
dire : **aucun de ses ponts natifs ne pose de couche sur une vue** (la frontière d'Apple ne lit que
GameController, des notifications et des marges sûres) ; la seule vue donnée à `gpu.md` est celle de
winit, adossée ; une vue d'éditeur (P3b) qui hébergerait sa couche ne doit pas être donnée à une
surface. La question est rappelée au §13.4.

**Qui crée, recrée et détruit la surface.**

| Opération | Fil | Pourquoi |
|-----------|-----|----------|
| créer la `GpuSurface` d'une fenêtre, et son lien d'affichage | partout par `create_surface(target, desc)` (`gpu.md` §4, amendement 5, ligne 16 (c)) : la taille de l'historique des heures d'affichage de la surface y est mise par `t3dd_gpu` depuis `gpu.timing.history_images`, dont la règle lit notre fait `display.max_refresh_hz` (§3.8), et la surface la garde jusqu'à sa fin ; Apple : `t3dd-window`, avec son `MainThreadToken` (sous AppKit, la frontière Metal crée sa vue fille sous les sous-vues de la vue reçue ; sous UIKit, une sous-couche ; puis `configure`, `display_link(desc, sink, main)` avec le `DisplayLinkSink` du fil de présentation, quand la ligne `[clock]` prend le lien, à partir de `presentation-L2` : `presentation-L1` ne pose aucun lien), puis la surface passe au fil de présentation ; ailleurs : `t3dd-present-<n>` | `gpu.md` §3.20 (P154, P155 ; amendement 4, ligne 1) ; `GpuSurface: Send` (amendement 1 de `gpu.md`, ligne 10) |
| acquérir, présenter, lire les heures et les comptes | `t3dd-present-<n>` | `gpu.md` §3.20 : `GpuSurface` n'est pas `Sync`, ses méthodes prennent `&mut self` |
| recréer (taille, échelle, écran, chaîne périmée) | **toujours en deux temps sous Apple** : `resize_layer(extent, main)` sur `t3dd-window` (surface prêtée : il repose le cadre de la vue fille et la taille de la couche), puis `recreate` sur `t3dd-present-<n>` ; ailleurs : `t3dd-present-<n>` seul, entre deux présentations | `gpu.md` §3.20, « Recréer, sur quel fil, sans attente », et sa demande 1 acceptée |
| régler le lien d'affichage (pause, reprise, latence k, plage) | Apple : `t3dd-window`, par le `DisplayLinkControl` (`set_paused`, `set_latency`, `set_rate_range`), **sans prêt de la surface** | `gpu.md` §3.20, §4, amendement 3 ligne 1 ; P154, P155 |
| détruire | Apple : **`t3dd-window` détruit lui-même la surface, quelle que soit la cause** : la fermeture de la fenêtre et l'arrêt du moteur ou de `window`, qui ferment la fenêtre, et les quatre fins qui la **gardent** (la perte de la carte, l'arrêt de `present`, son rechargement, la fin du fil de présentation sur une erreur ou une panique : §3.7, « Les fins de la surface qui gardent la fenêtre »). Le fil de présentation lui prête la surface sans la reprendre, par la case de prêt de la fenêtre (lot `presentation-L1`, `loan.rs`) ; si le fil de présentation finit pendant un prêt, le fil principal, qui tient alors la surface, la détruit au lieu de la rendre (le mot « orpheline », §3.7) ; sous iOS, à l'arrêt du moteur, le fil principal la détruit directement, sans remise (§3.7) ; la destruction, sur le fil principal, **invalide d'abord le lien** (`invalidate()` : plus aucun appel du délégué), lâche son délégué, retire la vue fille (ou la sous-couche) et rend son entrée de la table du fil principal de la frontière (`gpu.md` §3.20, amendement 3, lignes 1 et 7 ; P154, P170) ; **puis** la surface lâche son porteur de la fenêtre ; puis, seulement si la fenêtre se ferme, le fil principal lâche le sien, et la fenêtre native est détruite. **Ce design ne lâche pas une surface d'Apple sur un autre fil**, avec une seule limite, dite : un processus qui s'arrête net (profils `panic = "abort"` des outils et des bancs, `07-conventions-rust.md` ; ou une panique pendant une panique) ne détruit rien, et le système reprend tout à la fin du processus. Hors de cette limite, celle que `gpu.md` dit pour une surface lâchée ailleurs (le lien et la vue fille finis au premier appel suivant de la frontière sur le fil principal, la dernière image visible d'ici là) n'arrive pas par ce design (essais `apple_surface_destroyed_on_main_thread`, `failed_present_thread_hands_its_surface_to_the_main_thread`) ; ailleurs : `t3dd-present-<n>`, toujours **avant** que le fil principal lâche la fenêtre native (§3.7) | `gpu.md` §3.20, invariant 4 de son §10 |

**Aucun fil de l'image n'attend.** Les workers de frame n'appellent ni le système de fenêtres,
ni une acquisition, ni une présentation, ni GameInput, ni XInput : ils lisent des anneaux et des mots
atomiques. Les seules attentes de ce design sont sur `t3dd-window` (le système),
`t3dd-present-<n>` (bornées, §3.13), `t3dd-input-pad`, `t3dd-input-raw`, `t3dd-android-vsync`,
`t3dd-xr-frame` (le système, bornées par leur arrêt).

### 3.7 La fenêtre

**Une fenêtre se demande, le fil principal la crée.** `window.create` (une commande, sur le fil
qui sert la commande) écrit une demande dans la file des demandes (`window.request_capacity`
places, la file bornée sans verrou à plusieurs écrivains de `core.md`, `BoundedQueue`) et réveille
la boucle (le réveil de winit, `EventLoopProxy`, une fois par lot de demandes, hors de
l'image). Le fil principal la crée au tour suivant, avec l'`ActiveEventLoop` de winit, réserve
sa case dans la table des fenêtres (`window.max` cases, réservées au démarrage), et répond.

**Ce qui garde la fenêtre native en vie.** La fenêtre de winit est tenue par **deux** porteurs
au plus : le fil principal, qui seul l'appelle, et la surface de `gpu.md`, qui ne fait qu'en
lire les poignées pendant ses appels (`raw-window-handle` 0.6). Le porteur partagé
(`WindowKeepAlive`, qui réalise `SurfaceWindow` de `gpu.md` §4) est une **possession partagée
d'infrastructure**, hors des données de jeu (`07-conventions-rust.md` vise les données de jeu ;
une par fenêtre, prise hors d'une image, visible par `window.list`). La destruction native
arrive quand le dernier porteur lâche : la règle ci-dessous fait que c'est **toujours le fil
principal**, qui n'appelle la destruction qu'après avoir reçu la confirmation que la surface est
détruite. Sous macOS, une destruction lancée d'un autre fil bloquerait ce fil (W4) : elle
n'arrive donc jamais ailleurs.

**Le cycle de vie d'une fenêtre.** Une table, chaque état avec sa sortie et ce qui la fait :

| État | On y entre par | Porteurs de la fenêtre native | On en sort par, et ce qui la fait |
|------|----------------|:-----------------------------:|-----------------------------------|
| demandée | `window.create` (anneau des demandes) | 0 | créée par le fil principal → ouverte ; refus (table pleine `window.table_full`, écran absent, système) → la commande rend l'erreur, la case n'est pas prise |
| ouverte | création réussie : case prise, génération posée, événement `window.created` ; ou surface rendue par une fin qui garde la fenêtre (ligne suivante) | 1 (fil principal) | `present` allumé pour elle (premier allumage, rallumage après une perte de la carte, rechargement, `module.enable present`) → demande de surface au fil de présentation → avec surface ; `window.destroy` → fermée directement (aucune surface à rendre) |
| avec surface | `GpuSurface` créée et remise au fil de présentation | 2 | retrait par le système (Android en arrière-plan) → surface retirée ; **`present` arrêté pour elle, la fenêtre gardée** (perte de la carte et `gpu.lost.policy = reopen`, arrêt ou rechargement du module `present`, fin du fil de présentation sur une erreur ou une panique) → surface détruite par le chemin du §3.6 (sous Apple, prêtée sans retour et détruite sur le fil principal), porteur de la surface lâché → ouverte ; `window.destroy`, `CloseRequested` avec la politique `stop`, arrêt du module **`window`** ou du moteur → en fermeture |
| surface retirée | `suspended` de winit (Android) : la poignée de main ci-dessous | 1 | `resumed` → demande de surface → avec surface ; `window.destroy` → fermée |
| en fermeture | demande de destruction de la surface envoyée au fil de présentation (sous Apple : le fil de présentation prête la surface au fil principal sans la reprendre, et le fil principal la détruit lui-même, §3.6) | 2 puis 1 | confirmation reçue (surface détruite, son porteur lâché) → fermée |
| fermée | le fil principal lâche son porteur : la fenêtre native est détruite **sur le fil principal** | 0 | la case est rendue, génération augmentée ; événement `window.destroyed` ; une poignée ancienne est refusée (`window.stale_handle`) |

Les états « cachée », « réduite », « agrandie », « occultée », « sans focus » sont des
**drapeaux** d'une fenêtre ouverte ou avec surface, pas des états : ils changent le rythme
(§3.12) et les entrées (§3.9), jamais la vie de la fenêtre. Ceux qui se demandent se demandent
par `window.set` (§9) : `visible` (montrer, cacher), `minimized` (réduire, rendre), `maximized`
(agrandir, rendre), `focus` (demander le premier plan ; le système peut le refuser, et le résultat
le dit), `attention` (demander l'attention du joueur sans prendre le focus). Chacun passe par la
file des demandes et s'applique sur le fil principal (winit : `set_visible`, `set_minimized`,
`set_maximized`, `focus_window`, `request_user_attention`, sûrs) ; ce que le système a fait
réellement revient par les avis de la fenêtre et se lit par `window.get`. Une fenêtre cachée ou
réduite n'a aucune image due (`present.occluded_policy`).

**Une fenêtre de taille nulle.** Une fenêtre réduite peut annoncer une taille nulle (sous Windows,
d'après la conduite de winit : non vérifié, lot `fenetre-L1`). Une surface de taille nulle n'est
**jamais** demandée à `gpu.md` (une chaîne d'images de taille nulle n'est pas une demande valide) :
la sortie passe en pause, aucune image n'est due, et la surface se recrée à la première taille non
nulle. Le même chemin vaut pour une taille plus grande que ce que la surface admet : elle est
ramenée à la borne lue sur la surface, et le dit (`window.get`).

**La fenêtre retirée par le système** (Android en arrière-plan ; demande de `gpu.md` §13.6).
winit appelle `suspended` sur le fil principal ; après le retour, le système peut libérer la
fenêtre native. Le fil principal envoie donc au fil de présentation « détruis la surface » et
**attend sa confirmation avant de rendre la main** : une attente sur le fil principal, qui n'est
pas un fil de l'image. Sa durée est bornée par construction : toute attente du fil de
présentation est bornée (§3.13), et il lit sa demande entre deux attentes. Si la confirmation
tarde au-delà de `window.surface_release_warn_ms`, l'attente **continue** (rendre la main
laisserait le système libérer une fenêtre que la surface lit encore) et le retard se dit
(`window.surface_release_slow`, journal et événement) : c'est un défaut à corriger, jamais une
course permise. Au retour (`resumed`), la surface se recrée par le chemin ordinaire. Sous iOS,
`Occluded(true)` arrive à l'entrée en arrière-plan (W5) : la présentation s'arrête et aucune
soumission ne part tant que la fenêtre est occultée (le système n'admet pas de travail de la
carte graphique en arrière-plan, d'après l'étude du code de jeu : non relu ici, lot
`fenetre-L2`).

**Modes, taille, écran.** `window.set` change le titre, la taille, la position, le mode
(`windowed`, `borderless` sur l'écran nommé, `exclusive` avec un mode vidéo de l'écran), les
décorations, le curseur (visible, caché, confiné, verrouillé) et la méthode de saisie. Le
changement se fait sur le fil principal ; le **redimensionnement ne vide jamais la carte
graphique** : la surface se recrée au tour suivant du fil de présentation, l'ancienne chaîne
part à la file de retrait de `gpu.md` §3.20, et l'image en cours se présente dans l'ancienne
taille ou est sautée et comptée (`gpu.md`). Ce que voit le joueur pendant un redimensionnement
à la souris : la dernière image, agrandie par le système, jusqu'à la première image à la
nouvelle taille. Le plein écran exclusif change le mode de l'écran, donc sa cadence : c'est un
changement d'écran (§3.8).

**Fermer.** `CloseRequested` émet `window.close_requested` ; la politique `window.close_policy`
dit ce qui suit : `stop` arrête le moteur proprement (défaut de l'hôte « jeu »), `notify` ne
fait que l'émettre (défaut de l'hôte « éditeur », qui demande si un document doit être gardé).

**L'arrêt, et iOS, où la boucle ne rend jamais la main.** Partout, l'arrêt du moteur ferme
d'abord les surfaces (chacune par le chemin de la table ci-dessus), puis les fenêtres, puis sort
de la boucle ; `WindowPump::run` rend alors la main à la façade. Sous iOS (et le Web), la boucle
de winit ne revient jamais : l'arrêt se fait dans le rappel de sortie de winit (`exiting`), sur
le fil principal, dans le **même ordre** (les surfaces, détruites sur le fil principal puisque la
couche l'exige, puis les fenêtres) ; le processus est ensuite fini par le système, et
`WindowPump::run` ne rend pas la main. L'essai `shutdown_releases_surfaces_before_windows` le
vérifie sur le backend de référence, la sortie de la boucle simulée des deux façons.
**L'arrêt du module `gpu` vient après** (il est requis par `present`, qui s'arrête d'abord) : il
peut être retenu **une fois**, au plus `gpu.device.close_wait_ms`, le temps que chaque file atteigne
sa dernière valeur soumise (`gpu.md`, amendement 2, ligne 1). Cette attente ne demande rien aux
fenêtres et **n'attend pas les surfaces** (`gpu.md` amendement 5, ligne 6, P194) : sous iOS, elle
tombe dans le rappel de sortie, sur le fil principal, après que ce fil a détruit les surfaces, et y
reste bornée ; ailleurs, une surface peut vivre encore, sa destruction finissant sur le fil
principal (Apple) ou sur son fil de présentation (§3.7, ci-dessous) : le cœur natif de l'appareil,
possédé ensemble par l'appareil et ses surfaces vivantes, ne se rend qu'avec la dernière.
La destruction d'une **surface** n'attend jamais (sa chaîne part à la file de retrait de `gpu.md` ; si l'appareil est déjà fermé, la fin de la surface la rend directement quand l'attente de F3 a été atteinte, et la garde jusqu'à la fin du processus sinon (`gpu.md` P194)) :
la poignée de main d'Android et la fermeture d'une fenêtre restent sans attente sur le travail de
la carte.

**Les fins de la surface qui gardent la fenêtre** (aucun plantage et aucune fenêtre perdue à la
perte d'une carte : `gpu.md` §3.21 et DEC-241, qui rouvrent la carte et continuent). Quatre causes
finissent la surface d'une fenêtre sans fermer la fenêtre ; le module `window` ne requiert pas
`gpu` (§3.3) et reste allumé dans les quatre.

**Où tourne l'arrêt, et pourquoi il n'attend personne.** `stop` et `install` d'un module tournent
au nœud exclusif S3 du **lot de service**, sur un worker de frame, jamais sur le fil du conducteur
(`core.md`, « Le lot de service : où et quand tourne l'entretien des modules », l. 1100-1116, et sa
table des fils, l. 2572), avec un budget : une part du budget du lot, lui-même une fraction du pas,
« donc une piste n'attend jamais plus qu'une fraction de pas par étape de module » (l. 1133-1136 ;
environ 0,52 ms à 120 pas par seconde avec les défauts, l. 3320-3330). L'arrêt de `present`
**n'attend donc ni le fil principal ni un fil de présentation** : pour chaque sortie, il lève le
jeton d'arrêt de son fil de présentation et le réveille, puis rend la main. La destruction se fait
ensuite, hors du lot de service :
- **sous Apple** (macOS ; iOS et iPadOS hors de l'arrêt du moteur), le fil de présentation, à son
  tour de boucle suivant (borné), met la surface dans la case de prêt de sa fenêtre si elle est chez
  lui (prêtée ou rendue : les échanges de « Une fin du fil de présentation pendant un prêt »,
  ci-dessous), marquée « à détruire », sans la reprendre, réveille la boucle (`EventLoopProxy`) et finit ; il ne passe pas
  par la file des demandes, qui pourrait être pleine. Le fil principal lit l'état de chaque case de
  prêt **au début de chaque lot de demandes** (une lecture atomique par fenêtre, rien d'autre quand
  rien ne se passe) ; à ce tour, il détruit dans l'ordre du §3.6 : le lien invalidé, son délégué
  lâché, la vue fille (ou la sous-couche) retirée, l'entrée de la table de la frontière rendue,
  puis le porteur de la fenêtre que tenait la surface ; la fenêtre garde celui du fil principal
  (état « ouverte », §3.7), et la case passe à « aucune surface » ;
- **sous Windows, Linux et Android**, le fil de présentation détruit lui-même sa surface à ce tour,
  pose « aucune surface » dans la case, et finit ; la fenêtre est gardée de même. Que deux chaînes
  sur une même fenêtre soient refusées est écrit pour Vulkan (« si la fenêtre native est déjà
  associée à une chaîne d'images de Vulkan, `VK_ERROR_NATIVE_WINDOW_IN_USE_KHR` doit être rendu »,
  page `vkCreateSwapchainKHR`, https://docs.vulkan.org/refpages/latest/refpages/source/vkCreateSwapchainKHR.html,
  lue le 2026-11-28) ; pour DXGI : non vérifié (lot `d3d12-L4`) ; la règle d'ordre ci-dessous
  tient quelle que soit l'API ;
- **sous iOS et iPadOS, à l'arrêt du moteur**, les arrêts des modules tournent dans le rappel de
  sortie de winit, sur le fil principal lui-même (ci-dessus, « L'arrêt, et iOS ») : ce fil **détruit
  directement** chaque surface (il lève le jeton du fil de présentation, reprend la surface dans la
  case de prêt, que ce fil y met à son tour de boucle suivant, puis la détruit dans le même ordre),
  sans remise à un tour suivant. Il attend ces dépôts **par un sommeil réveillé, jamais par une
  boucle active** : `park_timeout` sur le fil principal, chaque fil de présentation faisant `unpark`
  du fil principal après son dépôt, et le fil principal relisant les cases à chaque retour (U1) ;
  l'attente reste bornée par les tours bornés des fils de présentation, avec l'avertissement de
  `window.surface_release_warn_ms` ;
- **si le fil principal ne tourne plus** (le processus finit), rien n'est détruit : c'est la limite
  déjà écrite au §3.6 (le système reprend tout à la fin du processus).

**La fermeture de la carte, après des surfaces qui peuvent vivre encore.** L'arrêt de `gpu` vient
après celui de `present` (ordre inverse du tri), peut-être au même nœud S3, alors que des surfaces
attendent encore leur destruction sur le fil principal ou sur leur fil de présentation. Deux cas :
après une **perte** de la carte, la frontière n'attend pas et garde les objets de l'appareil perdu
jusqu'à la fin du processus (`gpu.md`, F3, « Après une perte de l'appareil ») : une surface détruite
plus tard ne libère donc rien sous la carte ; après un **arrêt ordinaire** (`module.disable gpu`, en
cascade, ou l'arrêt du moteur), l'attente unique de F3, au plus `gpu.device.close_wait_ms`, est la
seule attente permise dans un arrêt de module ; elle ne couvre pas les surfaces : le cœur de l'appareil est possédé ensemble par l'appareil et ses surfaces vivantes, et la dernière surface le rend sans rien attendre, ou le garde si la carte n'a pas fini (`gpu.md` amendement 5, ligne 6, P194).

**Jamais deux surfaces sur une fenêtre : l'ordre.** Un rallumage (`module.enable present`, le
rechargement, la réouverture après une perte, la reprise d'une sortie ci-dessous) peut arriver
avant que la destruction précédente soit finie, et même avant que l'ancien fil de présentation ait
remis sa surface (il peut être encore dans un appel `present`, non borné, ou dans une acquisition,
une seconde au plus sous Metal, §3.13). Une surface ne se crée sur une fenêtre **que quand sa case
de prêt dit « aucune surface »**, et le fil neuf **prend** la case avant de créer :
1. sous Apple, le fil neuf ne pose sa demande de création que par l'échange « aucune surface »
   → « prêtée » sur la case de sa fenêtre ; tant que l'échange échoue (l'ancien fil n'a pas encore
   remis sa surface, ou elle attend sa destruction sur le fil principal), il ne pose rien. Le fil
   principal lit d'abord les cases de prêt et détruit les surfaces marquées, puis prend les demandes
   dans leur ordre, et ne crée que sur une case « prêtée » par une création. Une création ne passe
   donc jamais devant la destruction de la même fenêtre, même si l'ancien fil est encore dans un
   appel du système ;
2. ailleurs, le fil neuf prend la case par l'échange « aucune surface » → « chez le fil de
   présentation », puis crée lui-même ; tant que l'échange échoue (l'ancien fil n'a pas encore
   détruit sa surface), il ne crée rien ;
3. **partout, le fil neuf est réveillé par le fait, pas par une relecture périodique.** Avant son
   échange, il écrit sa poignée `std::thread::Thread` dans la case d'attente de la case de prêt (une
   place) ; celui qui rend la case « aucune surface » (sous Apple, le fil principal qui détruit ;
   ailleurs, l'ancien fil de présentation) lit ensuite cette place et fait `unpark` du fil qui
   attend. Ces deux écritures et ces deux lectures sont en ordre `SeqCst` : ou bien le fil neuf voit
   « aucune surface » à son échange, ou bien celui qui libère voit sa poignée ; un `unpark` fait
   avant le `park` n'est pas perdu (U1). L'attente bornée n'est qu'un filet : `park_timeout`
   jusqu'à `window.surface_release_warn_ms`, puis l'avertissement (`window.surface_release_slow`)
   et l'attente reprend, sans coupure ; le jeton d'arrêt du fil neuf le sort de cette attente ;
4. **attendre l'ancienne surface n'est pas un départ raté** : cette attente ne consomme aucune
   reprise (`present.output.max_restarts`), et la sortie n'est pas `failed`.
Entre les deux, `present.status` et `present.output.list` disent la sortie `releasing` (« ancienne
surface pas encore remise », ou remise et pas encore détruite), puis `creating`, puis `running`.
Essai `restart_never_makes_two_surfaces_on_one_window` (§12).

**Une fin du fil de présentation pendant un prêt.** Le fil tourne pendant un prêt (création, taille,
échelle : la surface est alors sur le fil principal, §3.6) et peut finir à ce moment, à l'arrêt, sur
une erreur ou sur une panique. C'est alors **le fil principal, qui tient la surface, qui la détruit**. La case de
prêt porte un mot d'état, changé seulement par échange atomique (comparaison-échange en `AcqRel`,
lecture en `Acquire` : la surface déposée est vue de celui qui lit le mot ; un échange qui échoue
relit le mot et applique la règle de l'état lu : le fil qui trouve « rendue » au lieu de « prêtée »
la marque « à détruire ») (« chez le fil de présentation », « prêtée », « rendue », « à détruire »,
« orpheline », « aucune surface ») :
- en finissant, quelle qu'en soit la cause (le jeton d'arrêt levé par l'arrêt de `present`, le
  chemin d'erreur, ou le garde qui tient la surface, lâché pendant le déroulement d'une panique),
  le fil de présentation fait : surface chez lui → la mettre dans la case, « à
  détruire », réveiller la boucle ; surface **prêtée** (création comprise, la surface n'existant
  pas encore) → « orpheline », sans rien d'autre ; surface **rendue** mais pas encore reprise → la
  marquer « à détruire » et réveiller la boucle ;
- le fil principal, en finissant l'appel prêté, fait l'échange « prêtée » → « rendue » : s'il
  échoue parce que le mot dit « orpheline », il **détruit** la surface au lieu de la rendre (une
  surface tout juste créée comprise), dans l'ordre du §3.6, et pose « aucune surface ».
Il l'apprend donc **sans attendre ni scruter** : un échange atomique à la fin de chaque prêt, ce
qu'il fait de toute façon ; rien quand aucun prêt ne finit. Aucun chemin ne laisse un lien, une vue
fille ou une surface sans propriétaire. Essai : `failed_present_thread_hands_its_surface_to_the_main_thread`,
qui joue aussi une panique pendant un prêt de création et pendant un prêt de taille (§12).

| Cause | Qui rend la surface au fil principal (Apple) | Ce qui suit | Lot, essai |
|-------|----------------------------------------------|-------------|------------|
| **la perte de la carte**, avec le défaut `gpu.lost.policy = reopen` (DEC-241) | chaque fil de présentation, au jeton d'arrêt que l'arrêt de `present` lève (`present` requiert `gpu` et s'arrête avant lui, `gpu.md` §3.21) | l'arrêt rend la main sans attendre ; `gpu` ferme l'appareil perdu sans attendre et le rouvre (la réouverture en cascade, demandée à `core.md`, §13.6) ; au rallumage, l'`install` de `present` relance un fil par fenêtre ouverte qui veut une surface ; la surface neuve suit la règle d'ordre ci-dessus, puis demande son image (`request(stage)`, §3.12) | le chemin : `presentation-L1` (`module.rs`, `thread.rs`, `loan.rs`) ; l'essai `device_loss_keeps_windows_and_recreates_surfaces` : `presentation-L2`, après `gpu-L8` (la réouverture) |
| **l'arrêt du module `present` seul** (`module.disable present`) | de même | les fenêtres restent ouvertes, sans surface, leurs entrées toujours lues ; aucune image due, aucun fil de présentation, aucun réveil ; `module.enable present` les rend comme au rallumage | `presentation-L1` ; `present_stop_keeps_windows` |
| **le rechargement de `present`** (un réglage appliqué par « rechargement (module) », comme `present.path.force` ou `present.wait.method`, §9) | de même | un arrêt puis un allumage : les deux lignes ci-dessus, dans cet ordre ; les fenêtres, leurs identifiants et leurs générations ne changent pas | `presentation-L1` ; `present_reload_recreates_surfaces_in_kept_windows` |
| **un fil de présentation qui finit sur une erreur ou une panique** | sur une **erreur** (sa boucle rend une erreur, par exemple une recréation refusée) : le fil lui-même, avant de rendre l'erreur ; sur une **panique** (le jeu livré déroule les paniques, `07-conventions-rust.md`) : le **garde** qui tient la surface dans le fil, lâché pendant le déroulement ; dans les deux cas par le mot d'état de la case, prêt en cours compris (ci-dessus) | la sortie est **relancée toute seule**, un nombre borné de fois (ci-dessous) ; au-delà, elle reste `failed`. Limite : un processus qui s'arrête net (profil `panic = "abort"`, ou une panique pendant une panique) ne détruit rien, le système reprend tout à la fin du processus | `presentation-L1` (`thread.rs`, `loan.rs`, `restart.rs`) ; `failed_present_thread_hands_its_surface_to_the_main_thread`, `failed_output_restarts_a_bounded_number_of_times` |

**Après l'échec d'une sortie, la reprise** (le choix du mainteneur pour la perte de la carte,
appliqué à la sortie : DEC-241, « rouvrir et continuer », borné). `present.output.failure_policy`
(`restart` par défaut, ou `stay_failed`) et `present.output.max_restarts` (3 par défaut, de 0 à 100,
par sortie et par session) suivent **le modèle et les défauts de `gpu.lost.policy` et
`gpu.lost.max_reopens`** (`gpu.md` §9 : `reopen`, 3, de 0 à 100, global, immédiat). Avec `restart`,
le fil qui finit sur une erreur ou une panique (son chemin d'erreur ou son garde ; jamais à
l'arrêt), après avoir rendu sa surface, pose la commande interne `present.output.restart` pour sa
sortie, avec `reason = failure` (comme le module `gpu` pose sa réouverture depuis son fil de
veille, `gpu.md` §13.6), appliquée à la frontière de commandes suivante : un fil neuf, une surface
neuve par la règle d'ordre, une image. **Le compte de reprises** : posée en interne
(`reason = failure`), la commande avance ce compte d'un, et n'est posée que tant qu'il est sous
`present.output.max_restarts` ; lancée de dehors (sans `reason`), elle le remet à zéro. **Il revient
aussi à zéro de lui-même** après une marche sans échec de `present.output.healthy_run_ms` (§9) :
au moment d'un échec, si la sortie a marché au moins cette durée depuis sa dernière reprise, le
compte repart de zéro avant d'avancer ; une sortie saine qui échoue une fois par jour n'atteint donc
jamais la borne, et une sortie qui échoue à chaque départ l'atteint en `present.output.max_restarts`
reprises. Coût : une lecture d'horloge et une comparaison par échec, rien pendant la marche.
Chaque reprise est comptée (`restarts`, dans `present.status`), écrite au journal au niveau `warn`
avec la cause de l'échec, et émet `present.output_restarted` (la sortie, la cause, le compte) ;
chaque échec émet `present.output_failed` (la sortie, la cause, les reprises faites, la borne, et
si une reprise suit). Une commande qui ne peut pas être posée (file de commandes pleine) se compte
et laisse la sortie `failed`, dite. Au-delà de la borne, ou avec `stay_failed`, la sortie reste
`failed` : `present.status` dit la cause, le nombre de reprises faites, et la commande qui la
relance (`present.output.restart <output>`, lancée de dehors, qui remet son compte à zéro) ; un
outil, l'éditeur ou un agent la lance (règle n°3) ; **un jeu livré ne demande jamais au joueur de taper une commande** : la reprise y est
automatique, et la borne ne fait qu'empêcher une boucle d'échecs. Coût : rien tant qu'aucune sortie
n'échoue. Essai `failed_output_restarts_a_bounded_number_of_times` (§12).

**Ce que l'écran montre pendant ce temps.** Aucune image de nous : sous AppKit, la vue fille étant
retirée, la zone montre la vue de contenu de winit, adossée à une couche sans contenu à nous (ce
que le système y peint : non vérifié, relevé à l'écran de la machine de mesure par le lot
`presentation-L1` et dit au rapport de P2) ; sous UIKit, la couche de la vue sans sa sous-couche
(même chose) ; sous Windows, Linux et Android, ce que le système garde d'une fenêtre dont la chaîne
d'images est détruite : non vérifié ; il sera relevé à l'écran, sur la première machine de chaque
plateforme qui a un écran, par le contrôle complet d'avant fusion du lot qui y porte la première
fenêtre (`vulkan-L1` avec `presentation-L1` sous Linux et Android, `d3d12-L1` avec
`presentation-L1` sous Windows, `gpu.md` §14) et dit au rapport du chantier où cela arrive ; d'ici
là, le risque est au §13.2. Pendant une perte de la carte, la durée est celle de la réouverture, que
mesure `device_lost_reopens_modules` de `gpu.md` ; aucune image n'aurait pu être montrée,
l'appareil étant perdu.

**Plusieurs fenêtres** (T-EDI-6) : chacune a sa surface, son fil de présentation et son étage de
sortie de `frame.md` (§3.16) ; la table est bornée par `window.max`.

### 3.8 Les écrans

**Ce qui se lit sur chaque écran** (`DisplayInfo`, §4) : sa clé native (l'identifiant que le
système donne), son nom, sa position et sa taille en pixels, son échelle, sa **cadence
nominale** en cadence rationnelle (`Rate` de `core.md`) tirée des millihertz que donne winit, et
plus exacte là où la plateforme la donne en fraction (Windows : configuration des écrans, par la
frontière) ; sa **plage de cadence variable** (macOS : intervalles minimal et maximal de l'écran,
A1 ; Vulkan : genre et durée de rafraîchissement par `present_timing`, K1, lus par la surface ;
ailleurs absente, dite) ; ses **capacités HDR** (macOS : les trois marges EDR, A1 ; Windows :
luminances de la sortie, par `gpu.md` ; Vulkan : espaces de la chaîne) ; la carte graphique qui
le pilote (`gpu.md` §3.6, `GpuAdapterInfo::displays`, dont la clé est la même : demande à
`gpu.md` et à `core.md` d'un type commun, §13.6). **Sous macOS, quel `NSScreen` est l'écran de
winit**, par une voie sûre : l'identifiant d'écran que winit donne (`MonitorHandleExtMacOS::native_id`,
sûr, docs.rs de winit 0.30.13) est comparé à celui de chaque `NSScreen` de `NSScreen::screens`
(sûre avec le marqueur du fil principal) par `NSScreen::CGDirectDisplayID` (non marquée `unsafe`
dans `objc2-app-kit`, fiche docs.rs lue le 2026-11-28 ; la version du système qui l'offre n'est pas
lue, lot `fenetre-L2` ; à défaut, la clé `NSScreenNumber` de `deviceDescription`, sûreté non relue) ;
le pointeur brut que winit offre aussi (`ns_screen`) n'est **jamais** employé, ce qui demanderait un
`unsafe` hors frontière ; si aucune voie sûre ne tient au lot, la correspondance devient une
fonction de la frontière d'Apple, avec ses lignes d'audit, avant d'être écrite.

**Quel écran porte une fenêtre.** Celui que le système attribue à la fenêtre, lu par winit
(`current_monitor`) ; sous Windows, c'est celui qui a la plus grande intersection avec la
fenêtre (règle du système, non relue aujourd'hui, lot `fenetre-L1`). Quand cet écran change, la
fenêtre reçoit la cadence, la plage et le profil HDR du nouvel écran : la surface se recrée si le
format ou la carte graphique change (hors de l'image), le pilote de rythme repart sur la
nouvelle cadence, et le conducteur fond le changement en `frame.interpolation.blend_ticks` pas
(`frame.md` §3.9) ; l'événement `frame.cadence_changed` part du conducteur.

**Suivre les changements à chaud** (EX-13), **sans rien réveiller au repos** (C-5, DEC-241).
winit 0.30 ne signale ni l'ajout ni le retrait d'un écran (aucun événement de ce genre dans W5 et
W6). Le fil principal relit donc la liste des écrans, dans cet ordre de préférence :

1. **sur avis du système**, là où il en donne un : sous Windows, `WM_DISPLAYCHANGE` reçu par la
   fenêtre cachée de niveau supérieur de la frontière, sur `t3dd-input-raw` (une fenêtre de
   messages seulement ne le reçoit pas, M7), qui pousse une demande de relecture ; sous macOS, la
   notification de l'application (A5), observée par la frontière d'Apple sur le fil principal ;
2. **à chaque événement de fenêtre qui peut la changer** (déplacement, changement d'échelle,
   redimensionnement, sortie d'occultation, plein écran), partout ;
3. **au réveil après un repos** : quand une sortie recommence à présenter, elle demande une
   relecture ; la première image après le repos part avec la liste gardée, et un changement vu
   s'applique à l'image suivante, comme tout changement d'écran ;
4. **tant qu'une sortie présente, et seulement là où aucun avis n'est lu** (Linux, Android, iOS),
   une relecture toutes les `window.display.poll_ms` millisecondes, faite par un réveil de la
   boucle que le fil de présentation demande au rythme de ses images : **aucun minuteur au
   repos**.

Une relecture compare avec la liste gardée et n'écrit rien quand rien ne change (D16) ; un
changement émet `window.display.added`, `window.display.removed` ou `window.display.changed` et
pousse les faits au registre (`reglages.md` §3.6). **Ce que coûte le repos** : rien de ce
chemin ; un écran branché pendant un repos sous Linux, Android ou iOS est vu à la première image
qui suit (le prix écrit de l'absence d'avis). La lecture de la liste par un autre fil se fait
sous un numéro de séquence ; une lecture qui croise une écriture recommence au plus
`window.display.read_retries` fois, puis rend la liste précédente, gardée à côté, et le compte
(`window.display_read_stale`).

**Les faits publiés** (`reglages.md` §3.6, famille `display.*`) : `display.count`,
`display.max_refresh_hz` (la plus haute cadence lue, nominale ou haut de plage, que lit
`gpu.timing.history_images`, demande de `gpu.md` §13.6), `display.any_hdr`,
`display.any_variable_refresh`. Ce qu'un écran donne en propre se lit par
`window.display.list`. Sous Windows, la cadence exacte de chaque écran se lit par la frontière
(FW5), qui relit la configuration des écrans quand elle a changé entre la requête de tailles et
la requête elle-même, au plus `window.display.config_retries` fois, puis rend la cadence de winit
et le dit.

### 3.9 Les entrées : appareils, enregistrements, anneaux, heure

**Un enregistrement de 64 octets par événement**, écrit par son producteur dans son anneau,
sans allocation (`InputRecord`, §4) :

| Champ | Taille | Pourquoi |
|-------|-------:|----------|
| heure, en nanosecondes de l'horloge monotone du moteur (`core.md`) | 8 | l'heure de l'événement : du système, ramenée à notre horloge, quand elle existe ; sinon celle de la réception |
| numéro d'ordre du producteur | 4 | l'ordre total dans un anneau, et le départage de deux heures égales |
| appareil (`InputDeviceId` : case et génération) | 4 | quel appareil ; une case réemployée change de génération |
| fenêtre (`WindowId`, forme compacte) | 4 | le focus ; 0 pour un appareil sans fenêtre (manette) |
| genre (touche, bouton, axe absolu, mouvement relatif, molette, toucher, texte, branchement) | 1 | ce que porte la charge |
| drapeaux : heure du système ou de réception, synthétique, injecté, répétition, débordement | 1 | ce que l'on sait de l'événement ; un événement injecté porte son drapeau jusqu'aux marqueurs |
| code (touche physique, bouton, axe) | 2 | l'élément de l'appareil |
| charge (deux `f64` pour un mouvement, valeur `f32` d'un axe, position et pression d'un toucher, ou position et longueur d'un texte dans l'anneau de texte) | 36 | la valeur ; un texte vit à part |
| réserve | 4 | alignement ; jamais lue |

**Un anneau par producteur, un seul écrivain** : les événements de winit (fil principal) ; les
rappels de GameController (un anneau à eux, écrit lui aussi sur le fil principal, par l'écrivain
que tiennent les gestionnaires de la frontière, PA4) ; le fil des manettes ; le fil des entrées
brutes (qui écrit aussi les lectures de GameInput, et en repli les états de XInput, seul lecteur
de l'un et de l'autre) ; l'injection par
commande, qui a plusieurs écrivains possibles
(tout fil qui sert une commande) et prend donc la file bornée sans verrou à plusieurs écrivains
de `core.md` (`BoundedQueue`), de la même taille, consommée par la même frontière (§3.10). Le fil
du chorégraphe n'en a pas : il ne produit pas d'entrée. Chaque anneau est un `SpscRing` de
`core.md`, de `input.ring_records` enregistrements, réservé à l'allumage du module ; le texte
(saisie, méthode de saisie) a son anneau d'octets, `input.text_ring_bytes`.

**Ce que l'on garde à côté des anneaux, pour lire sans consommer** (`InputStateBoard`, une case
par appareil, réservée) : les **sommes monotones** des mouvements relatifs (souris, molette),
en entiers à virgule fixe sur 64 bits, à l'échelle de la constante `MOTION_SUM_SCALE` (§9) ; les
derniers états des axes absolus (manches, gâchettes) avec leur heure, sous un numéro de
séquence ; les boutons tenus, en mots de bits atomiques. Un lecteur lit une **différence de
sommes** entre deux relevés : deux lecteurs d'une même image lisent la même chose (Q-11), et
aucun ne gêne l'autre. Tout est fait de mots atomiques : aucun verrou, aucun `unsafe`.

**Qui écrit la case d'un appareil.** Pour un appareil réel, **son seul producteur** : les axes
sous numéro de séquence n'admettent qu'un écrivain. Pour un appareil **injecté**
(`input.event.simulate`, plusieurs écrivains possibles), l'écrivain qui pousse l'enregistrement
avance aussi la case, par des opérations qui admettent plusieurs écrivains : les sommes par
addition atomique (l'addition ne dépend pas de l'ordre), les boutons tenus par « ou » et « et »
atomiques sur leur bit, la valeur d'un axe absolu injecté et son numéro d'injection dans **un
seul mot atomique** (valeur en 32 bits, numéro en 32 bits), sans numéro de séquence, et l'heure
de la plus récente injection par maximum atomique sur un mot à part. Ainsi la
lecture du début de l'image voit l'entrée injectée **comme une entrée réelle**, sans attendre la
frontière du pas (essai `injected_motion_seen_by_image_glance`). GameInput, et XInput en repli,
n'ont qu'un lecteur, le fil des entrées brutes : l'état d'où se tirent leurs fronts n'a jamais deux
écrivains.

**Un genre d'entrée, un seul producteur** (EX-3, EX-14 : un appui donne un front, jamais deux).
Dès qu'un chemin natif sert un genre d'entrée, l'autre chemin **se tait pour ce genre** : il
n'écrit aucun enregistrement de ce genre, et la case de l'appareil n'a qu'un écrivain. Le choix
est publié dans un mot de bits atomique de `InputStateBoard` (« genres servis en natif »), posé
par le module `input` à l'allumage d'un chemin natif et lu par l'autre producteur avant d'écrire
(une lecture atomique par événement, sur son fil, hors de l'image) ; un changement de chemin en
marche écrit d'abord un relâché synthétique pour chaque bouton tenu de l'ancien producteur, puis
bascule le mot. Par plateforme :

| Plateforme | Genre | Producteur retenu | L'autre chemin, et comment il se tait |
|------------|-------|-------------------|---------------------------------------|
| Windows | touches, boutons de la souris, mouvement relatif, molette | les entrées brutes (`t3dd-input-raw`), quand `input.mouse.path` prend le chemin natif | les événements de **fenêtre** de winit (touches, boutons, molette) ne sont pas écrits comme fronts ; winit ne garde que le **texte** (`KeyEvent.text`, la méthode de saisie), la position absolue du curseur et le focus ; ses événements d'appareil sont déjà coupés (ci-dessous) |
| Windows | manettes | **GameInput** pour **toutes** les manettes qu'il voit (amendement 12) ; **en repli seulement** (GameInput absent ou refusant l'API v4, `input.gamepad.fallback = allow`) : XInput tant que toutes les manettes branchées sont XInput, **ou** gilrs (Windows.Gaming.Input) pour **toutes** dès qu'une manette que XInput ne voit pas arrive, ou quand le retard mesuré du fil rend XInput plus vieux que gilrs (ci-dessous) | tant que GameInput sert, ni XInput ni gilrs ne sont lancés ; dans le repli, Windows.Gaming.Input énumère aussi les manettes XInput : gilrs ne tourne **jamais** en même temps que la lecture de XInput ; à la bascule, XInput se tait (aucune lecture), puis gilrs démarre ; au retrait de la dernière manette non XInput, l'inverse ; un changement de chemin en marche (réglage, rechargement du module) écrit d'abord les relâchés synthétiques de l'ancien |
| macOS, iOS, iPadOS | touches, boutons de la souris, mouvement relatif | GameController (`GCKeyboard`, `GCMouse`), quand `input.mouse.path` prend le chemin natif | winit n'écrit plus de fronts de touches ni de boutons, ni de `DeviceEvent::MouseMotion` ; il garde le texte, la méthode de saisie, la position du curseur et le focus |
| macOS | manettes | GameController | gilrs n'est lancé que s'il est forcé (`input.gamepad.path = gilrs`), et GameController se tait alors pour les manettes |
| Linux, Android | touches, souris | winit seul | — |
| Linux | manettes | gilrs seul (il ne lit que des manettes) | — |

Essais, chacun dans le lot qui pose le chemin natif : `one_press_one_front_per_platform` (un appui
réel simulé par les deux chemins de chaque plateforme donne un seul front et une bascule `toggle`
qui ne s'annule pas ; les sommes de la souris ne doublent pas), au lot `entrees-L4` ;
`pad_kind_has_one_producer_on_windows` (une manette XInput, puis une manette non XInput branchée :
aucun front en double, relâchés synthétiques à la bascule ; et GameInput servant, ni XInput ni gilrs
lancés), au lot `entrees-L4`.

**Lire sans fin, jamais.** Une lecture sous numéro de séquence qui croise une écriture (une
souris à 8 000 Hz écrit sans cesse) recommence **au plus `input.read_retries` fois**, puis rend la
valeur du relevé précédent, gardée à côté, et le compte (`input.read_stale`, par appareil) ; le
temps d'une lecture du début de l'image est donc borné.

**Anneau plein.** Le producteur n'attend jamais : l'enregistrement qui ne tient pas est
**compté** (`input.ring_overflowed`, par producteur, regroupé en un événement par
`input.report_interval_ms` au plus) et la case de l'appareil reste juste
(sommes, états et boutons tenus sont écrits quoi qu'il arrive). La frontière suivante voit le
débordement et **resynchronise** les fronts sur les boutons tenus : aucune touche ne reste
enfoncée, aucun relâché n'est perdu ; ce qui peut se perdre, et se compte, est un appui plus
court que l'intervalle de débordement. La resynchronisation suit le tableau, qui voit déjà les écritures encore dans l'anneau : un appui ou un relâché daté après l'instant de la frontière en sort donc jusqu'à un pas en avance, à l'heure de la frontière, sans sa fenêtre, et son vrai enregistrement est ensuite jeté comme ne changeant rien. Rien n'est perdu ni joué deux fois ; seules l'heure et la fenêtre de ces quelques événements sont perdues, et seulement après un débordement, qui est déjà compté. Attendre que l'anneau soit vidé avant de resynchroniser garderait l'heure, mais laisserait une touche tenue tant que l'anneau n'est pas vidé.

**L'heure d'un événement, plateforme par plateforme.** Chaque enregistrement dit si son heure
vient du système ou de sa réception. La réception se date sur un fil qui dort jusqu'à
l'événement et ne fait rien d'autre : l'écart avec l'arrivée réelle est le délai de réveil du
fil, que B6 mesure (non mesuré ici).

| Producteur | Heure | Conversion vers l'horloge du moteur | État |
|------------|-------|--------------------------------------|------|
| fil principal (winit, toutes plateformes) | réception (winit 0.30 n'en donne pas, W7) | aucune | conçu ; macOS à mesurer ici (B6) |
| fil des entrées brutes (Windows) | réception par lots, sur un fil dédié, à l'horloge monotone de `core.md` | aucune | conçu sans être mesuré |
| GameInput (Windows), lu par le fil des entrées brutes (amendement 12) | **l'heure du système** de chaque lecture, en microsecondes, « quand l'entrée a été faite » (GI7) | la base de l'horloge de GameInput n'est pas écrite (GI7) : à chaque réveil, une paire de lectures (l'heure courante de GameInput, puis notre horloge monotone) donne l'écart, appliqué à chaque lecture du réveil ; l'erreur est l'intervalle entre les deux lectures, mesuré et publié (`input.gamepad.status`) ; le refus d'une heure trop loin (ci-dessous) s'applique | conçu sans être mesuré ; la base de l'horloge lue par le lot `entrees-gameinput` dans l'en-tête et sur la CI de Windows |
| XInput (Windows, en repli seulement), lu par le fil des entrées brutes | l'heure de la lecture (XInput ne date rien ; un état lu est celui du moment de la lecture) | aucune | conçu sans être mesuré |
| rappels de GameController (Apple) | l'heure de l'événement si la fiche la donne (non vérifié) | même base que l'horloge monotone d'Apple si la fiche le confirme (non vérifié, lot `apple-pont-L1`) ; sinon réception | conçu ; à mesurer ici (B6) |
| fil des manettes (gilrs) | Linux : l'heure du noyau (G2), en heure murale ; macOS, Windows (en repli) : l'heure murale prise par gilrs à la création de l'événement (G2) | l'écart entre heure murale et horloge monotone, relu à chaque événement (deux lectures d'horloge) | conçu sans être mesuré ; macOS à mesurer ici (B6) |
| injection (`input.event.simulate`) | l'heure de l'acceptation de la commande, ou celle que l'appel donne (rejeu d'une suite enregistrée), à au plus `input.inject.time_window_ms` de l'acceptation, avant ou après, sinon l'appel est refusé `input.time_out_of_range` (amendement 8 point 79) | aucune | essais |

Une heure du système plus récente que la réception, ou plus ancienne qu'elle de plus de
`input.timestamp.max_skew_ms`, est **refusée** : l'enregistrement prend l'heure de réception, et
le refus se compte (`input.stamp_rejected`, par producteur). Une horloge murale qui saute (mise à
l'heure du système) ne peut donc pas dater un événement dans le futur ni loin dans le passé.

**Les appareils, branchés et retirés à chaud.** Une table de `input.devices.max` cases ; chaque
case a un état, et un seul compte (les appareils présents) :

| État | On y entre par | Compté présent | On en sort par, et ce qui la fait |
|------|----------------|:--------------:|-----------------------------------|
| libre | le départ ; la case rendue | non | branchement vu par un producteur → branché ; table pleine : refus compté (`input.device_table_full`), l'appareil n'est pas lu |
| branché | branchement (gilrs, entrées brutes, avis d'arrivée d'un appareil par le rappel d'appareils de GameInput, avis d'arrivée suivi d'une lecture de XInput en repli, GameController, premier événement d'un appareil de winit) : génération augmentée, `input.device.added` | oui | retrait → retiré |
| retiré | retrait vu par le producteur : il écrit un relâché **synthétique** pour chaque bouton tenu, remet ses axes au repos, puis l'enregistrement de retrait | non | la frontière qui lit l'enregistrement de retrait le confirme → libre (la case revient à sa génération suivante, `input.device.removed`) |

Une case retirée n'est jamais réemployée avant la confirmation : un enregistrement encore dans
l'anneau ne peut pas être attribué au nouvel appareil.

**La perte du focus.** Quand une fenêtre perd le focus, le fil principal écrit un relâché
synthétique pour chaque touche et bouton tenus par cette fenêtre (`input.focus_loss.release`,
vrai par défaut) : le joueur ne retrouve pas une touche « collée » au retour (le symptôme
« appuyer deux fois » de CL-14).

**La souris brute.** Elle n'a ni accélération ni lissage (EX-12). winit livre un mouvement brut
(W6) partout ; deux chemins natifs le remplacent là où ils existent :

- **Windows** : la frontière inscrit la souris et le clavier aux entrées brutes de sa **fenêtre
  cachée de niveau supérieur**, sur `t3dd-input-raw` (la même fenêtre que celle des avis, §3.6), et les lit **par lots** (M2), avec l'option qui les
  reçoit en arrière-plan (S31) pour ne rien perdre au retour du focus. Comme une seule fenêtre
  par classe d'appareil peut être inscrite dans un processus (M1), le module demande d'abord à
  winit de ne plus écouter les événements d'appareil, puis s'inscrit, puis vérifie son
  inscription à chaque changement d'appareil ; une inscription perdue se refait et se compte
  (`input.raw_registration_lost`). L'ordre exact dans lequel winit inscrit et retire ses classes
  se lit dans son source (lot `win32-pont-L1`).
- **Apple** : `GCMouse` de GameController, dont les gestionnaires donnent les mouvements bruts
  (A2) ; ils tombent sur le fil principal (§3.6).

**Jamais de saut au recentrage du curseur** (CL-8). Le mouvement relatif ne se tire **jamais**
d'une différence de positions du curseur : il vient des chemins bruts (entrées brutes, `GCMouse`,
`DeviceEvent::MouseMotion` de winit), qui donnent le déplacement de l'appareil. Quand la souris
est verrouillée (`window.set { cursor: locked }`), le système tient le curseur là où il le peut
(winit sous macOS et Wayland) ; là où winit ne le peut pas (sous Windows, d'après sa
documentation : non relu mot à mot, lot `fenetre-L1`), le curseur est confiné et caché, et un
recentrage éventuel par le fil principal ne change aucun déplacement brut. Que le mouvement brut
de chaque plateforme ne contienne jamais un recentrage fait par le programme : non vérifié par
plateforme, essai `cursor_recenter_never_jumps` (souris d'essai, recentrage simulé) et B6.

**Les manettes.** gilrs est le chemin commun de Linux (pile imposée, G1) ; ses valeurs, comme celles
de chaque chemin, sont brutes, sans zone morte (les zones mortes sont dans les profils de source de
la carte d'entrées, par joueur, §3.10). gilrs n'est **lancé que là où il sert** (§3.6) : sous
Linux ; sous Windows, **en repli seulement**, tant qu'une manette que XInput ne voit pas est
branchée (ci-dessous) ; sous macOS, seulement si `input.gamepad.path = gilrs`. Deux chemins natifs
retirent l'âge qu'ajoute un fil qui sonde à son rythme, et la perte d'un appui bref :

- **Windows : GameInput** (DEC-268, amendement 12 ; sources GI1 à GI9). Toutes les manettes que
  GameInput voit (Xbox, par ses pilotes ; les manettes HID qu'il sait lire par ses correspondances,
  dont celles d'autres constructeurs, GI9) passent par lui, et lui seul (un seul producteur,
  ci-dessus) :
  - **Le moteur d'exécution, choisi au démarrage.** À l'allumage d'`input` (le chemin des manettes
    n'étant pas `off` ; sans le module `window`, seulement si ce chemin est nommé, `auto` valant
    alors `off`, §3.6, §3.19),
    le fil `t3dd-input-raw` charge le moteur d'exécution de GameInput par la frontière (FW7).
    **La règle de Microsoft** (GI4) : des trois candidats, celui de Windows (`GameInput.dll`,
    dossier du système), le redistribuable installé et celui livré à côté de l'exécutable
    (`GameInputRedist.dll`), **le plus récent** (la plus haute version de fichier). **Ce que ce
    design y ajoute, par son choix et non par GI4** : (1) à version égale, celui du jeu, puis
    l'installé, puis celui de Windows, parce que la copie du jeu est celle avec laquelle le jeu a été
    essayé ; (2) **si le candidat retenu échoue** (une autre architecture, `0x800700D8`, GI4 ; un
    moteur trop ancien qui refuse l'API v4, `E_NOINTERFACE`, GI6 ; un échec de chargement), **le
    suivant dans l'ordre est essayé**, jusqu'au dernier, parce qu'une copie neuve mais cassée ne
    doit pas cacher un moteur plus ancien qui porte la v4 ; chaque refus se compte et se dit
    (`input.gamepad.status`, la liste des candidats essayés et leur raison) ;
    `input.gameinput.runtime_source` ne garde qu'un candidat, pour les essais. Chaque bibliothèque se
    charge par son **chemin complet**, dans ces seuls dossiers, jamais par la recherche ordinaire de
    Windows (contre une bibliothèque piégée). **Quand aucun candidat ne sert, le chemin passe au
    repli** si `input.gamepad.fallback = allow` (défaut), **ou bloque les manettes, dit**, avec
    `block` ; la raison est celle du dernier candidat essayé, ou « aucun moteur trouvé », publiée
    (`input.gamepad.status`, événement `input.gamepad.path_changed`). **Un candidat chargé qui
    échoue** (aucune interface rendue) **reste chargé et n'est plus jamais appelé** (amendement 12,
    point 28) : rien n'écrit que son chargement ou son initialisation manquée n'a lancé aucun fil
    (GI12), et le décharger relèverait de la même précondition non lue que PW47 ; deux bibliothèques
    de GameInput peuvent donc être chargées dans le processus, dont une seule sert : qu'elles ne se
    gênent pas est `[à vérifier]` (PW49, l'essai `gameinput_failed_candidate_tries_the_next` sur la
    CI de Windows, avec deux moteurs présents) ; un candidat qui ne se charge même pas ne laisse
    rien. **Un seul moteur qui sert par processus** : **le premier qui a servi** (qui a rendu
    l'interface v4) reste celui du processus (sa bibliothèque n'est jamais déchargée avant la fin du
    processus, §10, invariant 1) ; une réouverture (rechargement du module) le reprend par le même
    chemin, et une réouverture qui en demanderait un autre
    (`input.gameinput.runtime_source` changé en marche) garde le premier et le dit
    (`runtime_fixed_for_process`) : le changement prend effet au redémarrage.
    **Pendant tout P2, le repli est vraisemblablement le cas général sous Windows** : rien ne livre
    encore les fichiers de GameInput avec un jeu (l'export qui les pose par défaut est en P8, question 9
    tranchée par DEC-273), et le moteur
    d'origine de Windows ne porte probablement pas l'API v4 (un moteur trop ancien pour exporter la
    fonction d'initialisation ne sert que la v0, GI6 ; à relever sur une machine Windows, B6) ; seule
    une machine où le redistribuable a été installé (GI5 : une commande d'installation pour le
    développement) prend GameInput. C'est dit au §13.1.
  - **Le fil, et aucun réveil au repos.** Le fil prend un **répartiteur** de GameInput (GI8) : les
    rappels ne tombent plus sur un fil de GameInput, mais sur `t3dd-input-raw`, quand il les
    exécute. La boucle du fil (FW2) attend **ensemble** ses messages, son arrêt et la **poignée du
    répartiteur**, qui « signale quand du travail est disponible » (GI8) ; **sans délai** au repos
    quand seul GameInput sert (en jeu, sous un seuil de réveil non nul, le délai tombe aux visées,
    ci-dessous). **Une seule règle pour le travail en file** (amendement 12, point 11) : réveillé
    par la poignée, le fil appelle **une** tranche de `Dispatch` (visée `input.gameinput.dispatch_quota_us`,
    une cible et non une borne, GI12), parcourt aussitôt les lectures des manettes que cette tranche a
    marquées, puis regarde ce que `Dispatch` a rendu : **s'il reste du travail** (`Dispatch` rend vrai,
    GI12), la source le dit à la boucle (`Rearm::Again`), qui **repasse sans attendre** : elle lit ses
    messages et son arrêt avec un délai nul (la souris à 8 000 Hz n'attend donc jamais plus d'une
    tranche), puis rappelle la source **même si la poignée n'est pas signalée** ; **s'il n'en reste
    plus**, la source rend `Rearm::Wait` et la boucle se remet en attente sur la poignée. Ainsi le
    quota a un sens (une tranche entre deux lectures de messages) et rien ne dépend de la façon dont
    la poignée se réarme, **que la documentation n'écrit pas** (GI12 ; PW46, `non vérifiée`) : dans
    les deux cas connus, la règle tient. **Poignée qui se remet à zéro d'elle-même au réveil** : du
    travail arrivé pendant notre tranche la relève, et ce qui restait en file est repris par
    `Rearm::Again`, sans attendre de signal ; aucune lecture ne reste en file. **Poignée qui reste
    levée tant que la file n'est pas vide** : le premier appel qui vide la file la baisse, et un
    réveil de trop ne coûte qu'une tranche vide. **Les deux cas qui casseraient** sont une poignée
    qui resterait levée **file vide** (la boucle se réveillerait sans fin), et un `Dispatch` qui
    rendrait « il reste du travail » sans rien livrer (du travail interne de GameInput, des éléments
    que nos rappels filtrés ne voient pas, un élément remis en file : rien de cela n'est écrit, GI12) :
    `Rearm::Again` ferait alors repasser la boucle sans fin, **un cœur à 100 %**, au repos, sans
    jamais passer par l'attente (amendement 12, point 25). Ils sont **gardés ensemble** : la source
    compte **les passages de suite qui n'ont rien livré** (aucune lecture, aucun avis), qu'ils
    viennent d'un retour d'attente immédiat (la poignée trouvée levée dès l'entrée dans l'attente) ou
    d'un `Again` ; un passage qui livre quelque chose remet le compte à zéro ;
    au-delà de `input.gameinput.stuck_handle_wakes` de suite, la poignée est **déclarée bloquée** :
    la boucle ne l'attend plus, et GameInput est lu **aux visées** (`ReadAims`, ci-dessous : juste
    avant chaque frontière de pas et chaque départ d'image tant que le jeu tourne, et toutes les
    `input.pad.rest_poll_ms` au repos), une tranche de `Dispatch` puis le parcours de l'historique
    à chaque visée ; rien n'est perdu (l'historique garde une demi-seconde, bien plus que l'écart
    entre deux visées), seuls l'âge et les réveils au repos deviennent ceux des visées ; c'est dit
    (`input.gamepad.status` : `wake = aimed`, raison `handle_stuck` ; `input.gamepad.path_changed`)
    et compté. **Une poignée déclarée bloquée le reste pour la session**, jusqu'au rechargement du
    module (rien ne dit qu'elle se remettrait). À une visée, une tranche qui rend « il reste du
    travail » ne fait pas repasser sans attendre : la tranche suivante attend la visée suivante, si
    bien qu'aucune boucle sans fin ne reste possible. L'essai `gameinput_handle_rearms_after_dispatch` (CI de Windows, vrai moteur) lit le
    vrai comportement ; les essais `gameinput_work_left_is_resumed_without_wait` et
    `gameinput_stuck_handle_falls_back_to_aims` (source d'essai, partout) jouent les quatre cas (le
    quatrième : un `Dispatch` d'essai qui rend toujours « il reste du travail » sans rien livrer :
    déclaré bloqué après `input.gameinput.stuck_handle_wakes` passages, puis lu aux visées, le fil
    au repos entre deux visées).
    **Aucun réveil périodique de notre fait** : rien n'arrive, rien ne réveille ; le seul réveil est
    l'arrivée d'une lecture ou d'un avis d'appareil.
  - **Une manette posée qui produit des lectures, et ce qui se passe au repos** (amendement 12,
    point 14). Qu'un appareil immobile produise des lectures (rapports HID répétés, bruit d'un
    manche) n'est pas écrit dans la documentation ; **s'il en produit, la conséquence entière, sans
    garde, serait** : le fil réveillé à la cadence des rapports de l'appareil ; chaque lecture qui
    change un axe d'un bruit écrirait un enregistrement d'axe (les valeurs sont brutes, sans zone
    morte, ci-dessus) ; le conducteur, qui compte comme neuf « un anneau d'entrées qui a du neuf »
    (`frame.md`, critère du neuf), se réveillerait et ferait dessiner : **tout le moteur
    redessinerait, une manette posée sur la table**, contre « aucun réveil au repos » (C-5, DEC-241).
    **Deux gardes,
    chacune avec un défaut** : (1) **un plancher de réveil des axes, au producteur**,
    `input.gamepad.axis_change_floor_permille` (**3 ‰** par défaut ; amendement 12, point 26, qui
    remplace la forme du point 14). **Il ne touche jamais à la valeur que le jeu lit** : la case de
    l'appareil (`InputStateBoard`) reçoit **chaque** valeur lue, exacte, avec son heure ; la
    frontière du pas et la lecture du début de l'image prennent la valeur d'un axe absolu dans cette
    case (§3.10), jamais dans le dernier enregistrement. Le plancher ne décide que **si un changement
    devient un événement**, c'est-à-dire un enregistrement dans l'anneau, qui réveille le conducteur
    et fait dessiner : un changement d'axe s'y écrit quand la valeur s'écarte du **dernier
    enregistrement** de cet axe d'au moins le plancher, **ou quand elle atteint une borne de sa
    course** (0 ou 1 pour une gâchette, −1 ou 1 pour un manche), **ou quand elle revient à la valeur
    neutre de l'axe** (0), quel que soit l'écart : une gâchette relâchée pas à pas, un manche qui
    revient au centre, un appui à fond s'écrivent donc toujours. Ce n'est **ni un lissage ni une zone
    morte** (EX-12) : aucune valeur n'est moyennée, retardée, recentrée ni retenue. **La lecture que
    ce design fait d'EX-3 pour les axes** : un axe est un état, lu exact à chaque usage ; un
    changement sous le plancher est dans la case, avec son heure, mais n'est pas un événement de
    l'anneau ; si rien d'autre ne réveille le moteur, l'image peut montrer un axe à moins du
    plancher de sa vraie valeur jusqu'au réveil suivant, jamais une borne ni le neutre manqués.
    **Le défaut, 3 ‰** : sous le pas d'un axe codé sur un octet (une gâchette de XInput va de 0 à
    255 : 1/255 ≈ 3,9 ‰), pour qu'un pas réel d'un tel axe soit toujours un événement ; il retient
    le bruit des axes plus fins (un manche sur seize bits a des pas de 0,03 ‰) ; un bruit d'un pas
    sur un octet fait alors dessiner, ce que C-5 et B6 relèvent par modèle ; c'est plus de soixante
    fois moins que la zone morte par défaut d'un moteur répandu (0,2, I2), que la carte d'entrées
    applique ensuite à sa place (§3.10) ; 0 fait un événement de toute lecture. (2) **Le seuil
    de réveil de GameInput** `input.gameinput.wake_threshold_permille`, **0 par défaut** (amendement
    12, point 26 : plus `auto` au plancher) : un seuil posé devient le seuil analogique du rappel de
    lecture (GI8 ; montré par la page des rappels, absent de la page de référence, GI12 : `[à
    vérifier dans l'en-tête]` ; s'il manque, le réglage est bloqué et dit), et une lecture sous le
    seuil ne réveille même pas le fil ; mais **à quoi GameInput compare ce seuil n'est pas écrit**
    (à la lecture d'avant, ou à celle du dernier rappel) : un retour au neutre fait de petits pas
    pourrait ne déclencher aucun rappel, et la case resterait, au repos, sur une valeur fausse. **Il
    n'est donc pas posé par défaut** : il le sera, par amendement, quand l'en-tête et B6 auront
    montré qu'une borne ou le neutre déclenchent toujours le rappel. Posé, un bouton réveille
    toujours, et un mouvement de manche sous le seuil reste dans l'historique : tant que le jeu
    tourne, le fil relit alors les manettes juste avant chaque frontière de pas et chaque départ
    d'image, par les visées (`ReadAims`). **Au repos**, donc, par défaut : une manette posée dont le
    bruit reste sous le plancher **ne réveille que le fil** de GameInput (une tranche et un parcours,
    sans événement : ni conducteur, ni image ; un réveil déclaré au §6) ; **une manette dont le bruit dépasse le
    plancher fait encore dessiner**, à la cadence de ses rapports : c'est un écart déclaré (§13.1,
    ligne de C-5), que le joueur ou le jeu lève en montant le plancher, et que **C-5 et B6 mesurent
    par modèle de manette sur une machine Windows** : lectures par seconde, enregistrements écrits,
    réveils du conducteur et images dessinées, manette posée (§12). La zone morte de la carte
    d'entrées ne l'empêche pas : elle s'applique à la frontière du pas, après le critère du neuf.
    **Où le plancher s'applique : à tout producteur de manettes, sur toutes les plateformes**
    (DEC-148) : GameInput et XInput (Windows), gilrs (Linux, et le repli de Windows),
    GameController (Apple), les événements de manette d'Android ; une seule écriture,
    `axis_moved` de `t3dd_input` (`src/axis_floor.rs`, lot `entrees-L2`), que chaque producteur
    appelle avant d'écrire un enregistrement d'axe (une comparaison) ; une même manette donne les
    mêmes événements partout. Ce que fait le producteur d'Android, dont le chemin exact est lu par
    `fenetre-L2`, y est vérifié par le même essai. **Une zone morte de bruit au producteur**
    (recentrer à 0 toute valeur proche du centre) **est écartée** : elle changerait la valeur
    elle-même, et la zone morte est un choix du jeu, par joueur, dans la carte (§3.10, EX-12).
  - **Chaque lecture, une à une, datée.** Le rappel de lecture (filtré aux manettes et contrôleurs)
    ne sert qu'à marquer la manette « à lire » dans une table fixe de la frontière ; après le
    `Dispatch`, le fil parcourt, pour chaque manette marquée, **toutes** les lectures arrivées
    depuis la dernière lue (`GetNextReading`, dans l'historique d'une demi-seconde par appareil,
    GI7), dans l'ordre : chaque lecture donne, par différence avec la précédente, ses fronts
    (appui, relâche) et ses axes, **à l'heure du système de cette lecture** (§3.9, table des
    heures). Un appui et son relâché arrivés entre deux réveils sont deux lectures : **deux
    fronts, jamais perdus** (EX-14), sans dépendre de ce qu'un rappel regroupe ou non. **La limite
    du matériel** : un appui plus bref que l'intervalle entre deux rapports de l'appareil n'est dans
    aucune lecture (l'appareil ne l'a jamais envoyé) ; aucun chemin ne peut le voir, et ce design
    n'en promet rien. Le seul cas où une lecture rapportée manque est un fil resté endormi plus d'une demi-seconde après une lecture (la
    lecture de référence a quitté l'historique, GI7) : il est **compté**
    (`input.pad_history_lost`, par manette), et la manette se resynchronise sur sa lecture
    courante, avec les relâchés synthétiques de ses boutons, comme après un débordement d'anneau.
  - **L'arrivée et le départ.** Le rappel d'appareils (GI9) donne d'abord chaque manette déjà
    branchée, puis chaque arrivée, départ ou changement, dans le même ordre que les lectures (GI8) ;
    en v4, ces premiers avis arrivent **après** l'inscription, par la file de travail, donc pendant
    une tranche de `Dispatch` sur ce fil, jamais pendant l'appel d'inscription (GI12 : l'énumération
    est toujours asynchrone en v4, l'énumération bloquante est retirée) ; l'état que nomme le rappel
    est de toute façon **épinglé avant l'inscription** (PW48), si bien qu'un avis qui tomberait
    pendant l'appel, sur ce même fil, trouverait un état valide :
    l'arrivée prend une case (génération augmentée, `input.device.added`), son nom vient de
    GameInput ; le départ écrit les relâchés synthétiques et remet les axes au repos (§3.9, table des
    appareils). L'identifiant stable de l'appareil (GI9) est gardé dans sa description, pour qu'un
    joueur retrouve sa manette d'une partie à l'autre (P7).
  - **La correspondance des boutons.** L'état d'une manette de GameInput (quatre boutons de face,
    croix, épaules, gâchettes de 0 à 1, deux manches de −1 à 1, boutons des manches, vue et menu,
    palettes) se range dans nos éléments **par position** (`Face(South)` pour le bouton du bas,
    quel que soit son libellé ; §3.10, la table des éléments d'`entrees-L2`) ; les libellés que
    l'appareil annonce, s'il en annonce (aucune page lue ne les décrit : `[à vérifier dans
    l'en-tête]` par `entrees-gameinput` ; absents, la description n'en porte pas), vont dans la
    description de l'appareil, pour les icônes de l'interface (P3b) ;
    un contrôleur qui n'est pas une manette (volant, manche de vol) donne ses boutons et ses axes
    comme un appareil générique, dans les codes de `BUTTON_CODES` et `AXIS_CODES`, un code au-delà
    étant refusé et compté (`input.unknown_code`) ; les boutons du système (guide, partage)
    appartiennent au système et ne sont pas lus.
  - **Les vibrations.** GameInput les porte (`SetRumbleState`, quatre moteurs de 0 à 1, appliqués
    seulement quand le jeu a le focus, GI9). Le chemin est écrit ici, codé en P7 avec la commande
    de retour de force pour toutes les plateformes (§13.1) : le jeu écrit l'état voulu d'une manette
    dans une case atomique ; le fil des entrées brutes l'applique à son réveil suivant, la dernière
    valeur gagnant ; la commande réveille le fil par un événement de la frontière, attendu avec les
    autres (FW9).
  - **Le focus.** Le moteur d'exécution livré à côté du jeu ne gère pas le focus (GI4) : la règle du
    focus du processus de ce design s'applique à GameInput comme à tout producteur hors du fil
    principal (amendement 8, points 26 et 44 : `input.background`, `accepts_presses`) ; l'entrée en
    arrière-plan n'est jamais demandée à GameInput.
  - **Ce que coûte ce chemin.** Aucune allocation de notre code en régime : la table des manettes
    de la frontière (une case par appareil, sa dernière lecture gardée, son dernier état) est
    réservée à l'allumage à `input.devices.max` cases ; les lectures sont des objets de GameInput,
    tenus et rendus un par un ; ce que GameInput alloue lui-même passe par **son propre tas**, que
    l'allocateur qui compte de C-2 ne voit pas : la CI de Windows le relève **hors du processus**
    (la mémoire privée du processus d'essai, lue par l'étape de CI avant et après dix mille lectures
    de la manette synthétique, sans code de plus dans la frontière) et le publie à part, en disant
    que c'est une croissance de mémoire et non un compte d'allocations (§6, §12). Aucun verrou sur le chemin d'une image : les fronts vont dans l'anneau du fil, les
    états dans les mots atomiques de la case (§3.9) ; aucun appel à GameInput hors de ce fil. **Rien
    ne coûte sans manette** (aucune lecture, aucun réveil de notre fait), et **rien n'est chargé**
    quand le chemin des manettes est `off` ou que le module `input` n'a jamais été allumé (ni
    bibliothèque, ni fil). Un module `input` **éteint en marche** après avoir chargé GameInput rend
    tout (rappels, lectures, appareils, poignée, répartiteur, interface) et son fil s'arrête, mais la
    bibliothèque **reste chargée jusqu'à la fin du processus** (§10, invariant 1 ; PW47), avec les
    fils que le moteur d'exécution y garderait : un écart déclaré au §13.1.
  - **Ce que le jeu en sait.** `input.gamepad.status` dit le chemin qui sert et pourquoi, le moteur
    d'exécution pris (origine, version, version d'API) ou la raison de son absence, les candidats
    essayés et la raison de chaque refus, si le repli est permis, la façon dont le fil est réveillé
    (`handle`, ou `aimed` après une poignée déclarée bloquée), et les comptes (lectures perdues de
    l'historique, changements que XInput n'a pas vus en repli, retours d'attente vides,
    changements d'axe retenus sous le plancher) ; `input.gamepad.path_changed` part à chaque changement ; `input.device.list` dit le
    chemin de chaque manette (`gameinput`, `xinput`, `gilrs`).
- **Windows, le repli (seulement quand GameInput manque ou refuse l'API v4, et que
  `input.gamepad.fallback = allow`)** : gilrs (Windows.Gaming.Input) est lancé tant qu'une manette
  que XInput ne voit pas est branchée (l'avis d'arrivée d'un appareil de jeu, sur
  `t3dd-input-raw`, suivi d'une lecture de XInput qui ne trouve pas de case neuve, le lance ; le
  retrait de la dernière l'arrête), et il lit alors **toutes** les manettes (un seul producteur,
  ci-dessus) ; sinon XInput, pour les manettes à ce protocole, par `rusty-xinput` (G4, sûr : aucune
  frontière à nous), lu par **un seul fil**, `t3dd-input-raw`, qui a le droit d'attendre le
  système, **juste avant chacun de ses deux usages**, quelle que soit la cadence de l'écran :
  - **avant chaque frontière de pas** : l'échantillonneur publie l'instant de sa dernière
    frontière et la période du pas de la piste des entrées (deux mots atomiques à nous) ; le fil
    vise la frontière suivante moins `input.pad.read_lead_us` ;
  - **avant chaque départ d'image** : chaque fil de présentation publie l'heure de son prochain
    départ (un mot atomique) ; le fil vise le plus proche moins la même avance ;
  - deux visées plus proches que l'avance se fondent en une lecture ; la boucle du fil attend ses
    messages avec un délai qui tombe à la lecture suivante (l'attente de messages de FW2, rien de
    plus), et `input.pad.read_lead_us = auto` vaut le **retard p99 mesuré** de ce réveil (calibré
    au démarrage, puis glissant, comme au §3.12) : jamais un nombre de machine ;
  - **au repos** (aucune frontière ni aucun départ depuis deux périodes), il lit toutes les
    `input.pad.rest_poll_ms`, pour qu'un appui réveille le jeu ;
  - chaque état lu passe le plancher de changement des axes (`input.gamepad.axis_change_floor_permille`,
    ci-dessus) avant d'écrire un enregistrement d'axe : une manette XInput posée et bruitée ne fait
    pas dessiner à chaque lecture du repos.

  **L'âge, depuis l'arrivée** (l = `input.pad.read_lead_us`) : pour la simulation, au plus
  T_s + l + r_s (une lecture par pas, juste avant sa frontière) ; pour l'affichage, au plus
  T_i + l + r_i ; à comparer à T_s + r_s et T_i + r_i pour une touche (§3.10). **Le choix, dans
  le repli, par le retard lu** : le repli (`input.gamepad.path` à `auto` sans GameInput, ou à
  `xinput`) prend XInput tant que l est plus petit que la période d'interrogation de gilrs sous
  Windows (8 ms, G2), et passe **toutes** les manettes à gilrs sinon (un seul producteur) : la
  simulation reçoit l'entrée la plus jeune des deux chemins du repli, quelles que soient la cadence
  du pas et celle de l'écran, et `input.gamepad.status` dit lequel sert et pourquoi. **Ce que coûte le fil qui attend** : rien quand aucune manette XInput
  n'est branchée (aucun délai armé : le fil ne se réveille que sur ses messages) ; sinon un réveil
  et un appel au système par manette, à chaque pas et à chaque image (fondus quand ils tombent
  ensemble), sur un fil qui n'est pas un worker (non mesuré, B6).

  XInput ne donne pas d'événement : un front se tire de deux états lus, et le numéro de paquet de
  l'état (G4) dit qu'un changement a eu lieu même quand les deux états lus sont égaux : un appui
  plus court que l'intervalle entre deux lectures ne se voit pas, et **se compte**
  (`input.pad_change_unseen`) au lieu de se perdre en silence : l'appui est perdu pour le jeu,
  seulement compté. C'est l'**écart déclaré du repli** contre EX-14, écrit au §13.1 (DEC-268 l'y
  réduit) ; une manette lue par gilrs sous Windows perd aussi un appui plus bref que son
  interrogation de 8 ms, **sans compte** (GI10 ; même ligne du §13.1). Les cases vides ne sont lues **qu'à l'avis
  d'arrivée** d'un appareil de jeu (l'interrogation d'une case vide est lente d'après l'usage
  courant, non vérifié, B6), jamais à intervalle.
- **Apple** : `GCController`, par des **gestionnaires** posés sur la file principale, comme la
  souris : chaque changement arrive dès que le système le donne, sans sondage. La lecture directe
  des éléments depuis un worker n'est pas prise : le fil permis pour ces lectures n'est pas
  établi (lot `apple-pont-L1`).

Le retour de force (vibrations, gâchettes) n'est pas dans P2, sur aucune plateforme : écart au §13.1 ;
sous Windows, son chemin par GameInput est écrit ci-dessus, pour P7.

**Le toucher, le stylet, le texte.** Le toucher passe par winit (absent de winit sous macOS, où
le pavé tactile est une souris, W5) ; chaque doigt a son identifiant, ses phases (début,
déplacement, fin, annulation) et sa pression quand l'appareil la donne. Le stylet a son chemin
natif écrit par plateforme (table des chemins, ligne `[pen]`) ; en P2 il n'a pas de lot, et ce
n'est pas faute de matériel : écart au §13.1, avec son coût. Le texte et la méthode de saisie
passent par winit (`Ime`, à permettre par fenêtre, W5), sauf sous iOS et Android où winit ne les
porte pas (chemin natif écrit, écart au §13.1) : la chaîne que winit donne est recopiée dans l'anneau
de texte, et l'enregistrement en porte la position et la longueur ; la saisie de texte est
éteinte par défaut dans un jeu (`window.ime_default`), allumée par l'interface quand un champ de
texte prend le focus (P3b).

### 3.10 L'échantillonnage au plus tard, et la carte d'entrées

**Deux points d'échantillonnage, deux lecteurs, aucun conflit.**

| Point | Qui le fait, sur quel fil | Ce qu'il lit | Ce qu'il en fait |
|-------|---------------------------|--------------|------------------|
| **la frontière de chaque pas** de la piste des entrées | le nœud 1 de `frame.md`, sur son worker, **au tout début**, avant l'étape (a′) qui applique les actions du pas (point d'accroche demandé au §13.6) | il **consomme** les anneaux jusqu'à l'instant où il s'exécute | la carte d'entrées change chaque geste reconnu sur un élément en **commande de jeu** typée, datée de **ce** pas, estampillée (joueur de la source, source de l'appareil, numéro par source), écrite dans les actions du pas ; il publie le relevé de sa frontière (sommes, derniers numéros, heure la plus récente) |
| **le début de chaque image** | le premier nœud du lot d'image (`PresentStage`), sur un worker de frame, puis une seconde fois juste avant la soumission (§3.11) | il **lit sans consommer** les sommes, les derniers états et les boutons tenus | il bâtit `InputSinceBoundary` : les valeurs des commandes d'entrée arrivées depuis la frontière du pas que l'image montre ; la présentation tardive (`LatePresentation`, `frame.md` §3.12) s'en sert pour la caméra et la visée |

Une entrée agit donc **une fois** sur la simulation (par la frontière, qui seule consomme) et se
**voit** dès l'image suivante (par la lecture du début de l'image), sans attendre le pas
suivant. La frontière ne lit jamais l'état « affiché » ; l'image ne change jamais la simulation,
sauf par une commande datée qu'elle envoie par le même chemin typé (la visée, `frame.md` §3.17
point 6, que la présentation tardive du jeu émet en P7).

**Une seule piste lit les appareils.** Les anneaux n'ont qu'un consommateur : seule la piste
des entrées (`input.track`, la piste principale par défaut) appelle l'échantillonneur à sa
frontière. Une piste d'aperçu ou de l'éditeur ne reçoit pas les appareils (l'éditeur reçoit
les siens par son interface, P3b) ; changer de piste se fait par commande, appliqué à un point
de service. Plusieurs joueurs sur une même machine jouent sur la même piste, chacun par
l'attache de ses appareils à son joueur (`play.binding.set` de `commandes.md` §3.16, un appareil
étant une source).

**L'ordre.** La frontière fusionne les anneaux par heure, puis par producteur, puis par numéro
d'ordre : un ordre total, qui ne dépend que des enregistrements. Un appui plus court qu'un pas
donne deux fronts, appliqués dans l'ordre (EX-14) : la commande voit « appuyé » puis
« relâché » dans le même pas, jamais rien.

**La carte d'entrées** (T-JEU-11, part de P2), **conçue à partir de nos besoins**. T-NON-47 et
DEC-206 excluent les noms **et le découpage** de la couche d'entrées du moteur étudié (contextes
empilés par priorité, actions, liaisons, modificateurs, déclencheurs, `etude-code-de-jeu.md`
§4.3) ; la forme qui suit part de cinq besoins, et chaque choix dit sa raison.

*Les besoins.* (1) Une action de jeu **est une commande** déjà déclarée, typée, relevée et
rejouée (DEC-132, `commandes.md` §3.16) : il ne faut pas un second catalogue d'« actions » à
tenir en accord avec le premier. (2) Le joueur remappe **toute** commande en jeu, inverse chaque
manche, règle la sensibilité d'au moins ±50 %, prend une bascule ou un maintien automatique à la
place d'un appui long (XAG 107, DEC-206), **par commandes** (règle n°3). (3) Une entrée
injectée suit le même chemin qu'une entrée réelle (PIL-13). (4) Rien ne coûte quand rien
n'arrive (D16), et la durée d'un geste est exacte au rejeu. (5) Un jeu a des états d'entrée (en
visée, sous l'eau, dans un menu) sans que leur mélange devienne une affaire d'ordre à
l'exécution.

*Comment d'autres font* (consulté le 2026-11-27, §3.2) : Steam Input déclare des actions et des
ensembles d'actions dans un manifeste, avec des couches qui remplacent des liaisons (I1) ; Godot
nomme des actions qui reçoivent des événements, avec une zone morte **par action** (I2) ;
`leafwing-input-manager` résout les conflits **à l'exécution**, la plus longue combinaison
l'emportant (I3) ; SDL nomme les boutons de face par leur **position** (I4) ; Visual Studio
Code ne garde qu'une table de raccourcis, chacun avec une **condition** sur des clés de contexte
que l'application pose, sans pile (I5). Le moteur étudié, lu dans son source le 2026-11-27 pour
le comparer, parcourt **à chaque image toutes** ses liaisons et toutes ses actions, et mesure la
durée de ses déclencheurs par le temps de l'image.

*La forme retenue*, quatre notions à nous :

| Notion | Ce qu'elle est | Pourquoi ce choix | Ce qu'elle fait mieux |
|--------|----------------|-------------------|-----------------------|
| **la commande d'entrée** (une commande `play = input` qu'un module du jeu déclare, `commandes.md`) | la cible d'une ligne, **sans objet intermédiaire** ; son argument est l'un de quatre genres de valeur : `press` (appuyé ou relâché), `scalar` (une valeur), `planar` (deux valeurs), `motion` (un déplacement relatif sommé sur le pas) | besoin 1 : le catalogue des commandes, gelé au démarrage, **est** la liste des actions ; le menu de remappage la lit par `input.command.list` | aucun accord à tenir entre deux catalogues ; une ligne vers une commande inconnue ou d'un autre genre se refuse **au chargement** (`input.map.unknown_command`, `input.map.kind_mismatch`) ; l'estampille et le rejeu sont ceux de toute commande |
| **la ligne** (`MapRow`) | `élément + geste + situations → commande + emplacement` ; l'élément est un élément physique nommé par sa **position** (touche physique, bouton de face sud, est, ouest, nord, gâchette gauche, manche droit, axe X de la souris) ; l'emplacement dit où va la valeur (`x`, `y`, `+x`, `−x`, `+y`, `−y` : quatre touches font une valeur `planar` en quatre lignes, sans objet « composite ») | besoins 1, 4 : une table plate, rangée au chargement par élément ; deux lignes sur le même élément et le même geste sont départagées par leurs situations, **au chargement** | à l'exécution, un front coûte **une** recherche dans la table de son élément et un test de masque par ligne de cet élément, quel que soit le nombre total de lignes ; aucun travail sans événement ; une ambiguïté se refuse au chargement en nommant les deux lignes (`input.map.ambiguous_rows`) au lieu de se résoudre à l'exécution par une priorité ou une consommation |
| **le profil de source** (`SourceShape`) | pour un joueur et un élément analogique (manche, gâchette, souris, molette) : zone morte (intérieure, extérieure ; **radiale** pour un manche, sur ses deux axes ensemble), sensibilité, courbe de réponse (exposant), inversion par axe, et un lissage facultatif (fenêtre en millisecondes, éteint par défaut) ; un enregistrement de taille fixe, **pas une chaîne d'objets** | besoins 2, 4 : la zone morte et la courbe sont des propriétés du **manche physique** du joueur, pas d'une ligne (Godot la met par action, I2 : deux actions sur un même manche n'ont alors pas la même zone morte) ; l'accessibilité (inversion par manche, sensibilité d'au moins ±50 %) se règle là, une fois | appliqué **une fois** par valeur lue de l'élément, partagé par toutes les lignes qui le lisent ; une fonction pure à champs fixes, sans appel indirect, sans allocation ; le joueur la règle par `input.shape.set` |
| **la situation** | un drapeau nommé par joueur (`aiming`, `underwater`, `menu`), au plus `SITUATION_BITS` par carte, tenus dans **un mot** de bits ; une ligne porte l'ensemble des situations qui doivent être vraies pour qu'elle serve (vide : toujours) ; posé par `input.situation.set` ou par le jeu, appliqué à la frontière suivante | besoin 5 : des états qui se combinent librement (en visée **et** sous l'eau) au lieu d'un ordre de pile ; la condition sur des clés de contexte d'I5, réduite à des bits | une ligne sert par **un test de masque** (`masque_ligne & situations == masque_ligne`) ; parmi les lignes d'un même élément et d'un même geste qui servent, **la plus précise** (le plus grand masque) l'emporte, et celles dont elle contient le masque se taisent ; deux lignes qui servent ensemble sans que l'un des masques contienne l'autre sont **refusées au chargement**, sauf si la carte les déclare ensemble (`together`) |

*Les gestes*, reconnus **sur l'élément**, une fois par joueur, à partir de l'**heure des
enregistrements**, jamais de l'horloge du pas : `down` (appui), `up` (relâche), `held` (tenu au
moins tant de millisecondes), `tap` (relâché avant tant de millisecondes), `double` (deux appuis
à moins de tant de millisecondes), `toggle` (chaque appui bascule la valeur : la bascule de
XAG 107). Les durées sont des valeurs de la ligne ; une ligne qui n'en donne pas prend celles du
joueur (`input.gesture.hold_ms`, `input.gesture.tap_ms`, `input.gesture.double_gap_ms`, portée
`user`, que le joueur règle pour son accessibilité). Un geste à durée **en attente** garde son
échéance dans une table de `input.map.max_pending_gestures` cases par joueur ; la frontière ne
regarde que les cases occupées, et une échéance tombée émet au pas qui la contient : le même
résultat au rejeu, puisque la commande est relevée. Le maintien automatique (XAG 107) est un
`toggle` sur une commande `press`.

**Le coût, et la mesure qui le montrera.** Par front : la recherche dans la table de son élément
(un tableau indexé par le code de l'élément, réservé au chargement), un test de masque par ligne
de cet élément, le profil de source pour une valeur analogique ; par pas : une lecture d'index
par anneau quand rien n'est arrivé, plus les cases de gestes en attente ; pour un axe relatif, la
somme du pas, et **une** commande par commande cible et par pas, seulement si la valeur change
(D16). Le travail suit le nombre d'**événements**, pas le nombre de lignes ni de commandes : un
pas sans événement ne coûte qu'une comparaison par anneau, que la carte ait dix lignes ou mille.
B10 `bench/carte-entrees` le chiffre (pas sans événement avec 1 000 lignes ; coût par front ;
précision d'un `held` contre l'heure injectée) ; **non mesuré**.

**Le remappage par le joueur, par commandes.** La carte du projet (`input.map.file`) est la
donnée de départ. Les lignes propres à un joueur vivent dans un réglage de portée `user` qui est
une **liste bornée de textes** (`input.map.player_rows`, `SettingList<SettingText>`, un type que
`reglages.md` §3.3 admet **aujourd'hui**, sans rien lui demander ; un réglage à clé n'irait pas :
il ne tient qu'une valeur scalaire par clé, sur un ensemble connu au gel, et les situations
viennent de la carte, chargée après le gel) : chaque élément de la liste est une ligne entière,
**situations comprises dans la valeur** (« commande emplacement situations élément geste »), que
le module vérifie contre la carte. Ses profils de source sont une autre liste,
`input.map.player_shapes` (« élément champs du profil »). **L'adresse est celle du profil**
(`input.map.player_rows@user:<profil>`, `reglages.md` §3.4) : une valeur par profil, lue pour
chaque profil vivant. **Le profil d'un joueur** : `reglages.md` lie un profil à un ou plusieurs
joueurs « par le module qui les crée (P2, P7) » ; en P2, **aucun module de ce design ne crée de
profil ni ne le lie** : c'est au module des joueurs de P7 (`mecaniques-de-jeu.md`), par
`setting.user.create` et son lien. **D'ici là**, une seule règle : quand l'hôte a **un seul
joueur local et un seul profil vivant**, ce profil est celui du joueur (le jeu solo remappe dès
P2) ; dans tout autre cas (deux joueurs sur un écran partagé, aucun profil, plusieurs profils sans
lien), `input.row.*` et `input.shape.set` **refusent par leur nom**
(`input.player_has_no_profile`, avec la raison et le renvoi à P7), et chaque joueur joue sur la
carte du projet : aucun joueur ne reçoit les lignes d'un autre. Les commandes : `input.row.set` remplace ou ajoute une ligne du joueur (même cible,
même emplacement, mêmes situations, nouvel élément ou nouveau geste), `input.row.remove` la
retire, `input.row.clear` rend la carte du projet, `input.shape.set` règle un profil ;
`input.element.wait` rend le prochain élément que touche le joueur (pour un menu de remappage,
borné par son délai). Chacune vérifie la ligne contre la carte (cible, genre, ambiguïté) **avant**
de l'écrire, par le registre des réglages (`setting.user.set`, `reglages.md`), donc sans fichier
à part ; la carte effective du joueur se rebâtit en travail de fond et s'échange au point de
service suivant. Le format du fichier et ses erreurs (une commande inconnue, un genre qui ne
colle pas, une ambiguïté) sont vérifiés au chargement, hors de l'image ; une carte refusée laisse
l'ancienne en place. Le format complet (champs, version, conversion vers les cartes d'entrées de
Trillion3D à l'export) s'écrit dans le lot `entrees-L2` et dans `docs/manual/` ; P6b et P7
l'étendent sans le changer (`etude-code-de-jeu.md` §8 : « le format de la carte d'entrées (P2 et
P6b) »).

**La carte en service, et sa fin.** Une carte (et la carte effective de chaque joueur) se lit
par la frontière **et** par la lecture du début de l'image (`InputGlance`, qui en tire les
valeurs des commandes d'entrée de la caméra et de la visée). Chacune prend, au début de son
travail, la carte courante et le numéro de son époque ; une carte remplacée n'est rendue qu'au
point de service où plus aucune frontière en cours **ni aucune image en vol** ne tient son époque
(la règle des époques de `gpu.md` §3.12, appliquée à une donnée du processeur). Essai
`input_map_swap_waits_for_image_glance`.

**Aucun lissage par défaut** (EX-12, LAT-F15) : `input.mouse.smoothing = off` ; un lissage choisi
est un champ du profil de source, qui dit sa fenêtre.

**Le rejeu, l'injection, les agents.** Les actions qu'écrit la frontière sont des commandes de
jeu comme les autres : relevées avec leur estampille, rejouées à l'identique (`commandes.md`
§3.8.3, §3.16) ; en rejeu, l'échantillonneur se tait (`input.replay_mutes_devices`). Une entrée
**injectée** (`input.event.simulate`, une commande) est écrite dans l'anneau d'injection, avec son
drapeau, et suit **exactement** le chemin d'une entrée réelle : même frontière, même carte, mêmes
lignes, mêmes commandes, même relevé, et la case de son appareil avancée comme celle d'un
appareil réel (ci-dessus, §3.9) (PIL-13, DEC-132) ; c'est ce qui permet à une IA de jouer, et au banc de
latence de mesurer le même chemin que le joueur (§12).

**L'âge à l'usage, borné** (EX-11). Notations : T_s le pas nominal, T_i l'intervalle entre deux
images, r_s le retard de départ d'un pas sur son échéance et r_i celui du départ d'une image
(tous deux publiés : `frame.status` et `present.status`).

| Usage | Âge d'une entrée arrivée à l'instant t, à son usage | Exemple de la règle, 120 pas et 120 images par seconde, sans retard |
|-------|----------------------------------------------------|----------------------------------------------------------------------|
| simulation | au plus T_s + r_s (la frontière suivante la consomme) | au plus 8,3 ms |
| affichage de la caméra | au plus T_i + r_i au début de l'image ; ramené à l'écart entre t et la soumission pour une entrée arrivée avant elle (§3.11) | au plus 8,3 ms, puis la durée de la préparation de l'image en moins |
| manette par GameInput (Windows ; amendement 12), lue à l'arrivée de chaque lecture | comme une touche : celui de la simulation ou de l'affichage ci-dessus, plus le délai de réveil du fil (mesuré par B6, comme pour les entrées brutes) ; l'heure est celle du système ; au repos, le premier appui réveille le fil à son arrivée | au plus 8,3 ms |
| manette par gestionnaires (GameController) | comme une touche : celui de la simulation ou de l'affichage ci-dessus | idem |
| manette XInput (Windows, **en repli seulement**), lue juste avant chaque frontière et chaque départ (l = `input.pad.read_lead_us`) | simulation : au plus T_s + l + r_s ; affichage : au plus T_i + l + r_i ; au repos, au plus `input.pad.rest_poll_ms` pour le premier appui | au plus 8,3 ms + l (l mesuré, non mesuré ici) |
| manette lue par gilrs (Linux ; Windows en repli) | celui de la simulation ou de l'affichage, plus, sous Windows, sa période d'interrogation (8 ms, G2, GI10) | au plus 8,3 ms + 8 ms sous Windows |

L'âge est **le même chemin** pour une touche, un bouton, un mouvement ou un toucher : la même
frontière, le même relevé ; une manette par GameInput arrive comme une touche, datée par le
système ; seule une manette du repli de Windows, **sans événement** (XInput) ou **interrogée**
(gilrs), a en plus l'écart entre son arrivée et sa lecture, écrit ci-dessus, et le repli `auto`
prend le plus petit des deux. Le test `input_age_same_for_every_kind` le vérifie par injection,
**XInput compris**, avec une source de manette d'essai sans événement, et des cadences de pas et
d'image différentes (T_i ≠ T_s, dans les deux sens) : l'âge relevé tient la borne de chaque ligne ;
l'essai `gameinput_age_is_that_of_a_key` (lot `entrees-gameinput`) fait de même avec une source
GameInput d'essai (des lectures datées, deux par appui bref) ; B6 le mesure par genre et par
plateforme sur de vrais appareils. **Sous Windows, par GameInput, une
manette a l'âge d'une touche** (DEC-268, amendement 12). **Seul le repli** (GameInput absent de la
machine, et `input.gamepad.fallback = allow`) garde un âge plus grand (en jeu, jusqu'à 8 ms de plus
par gilrs, `input.pad.read_lead_us` de plus par XInput ; au repos, jusqu'à
`input.pad.rest_poll_ms`, 16 ms par défaut, pour le premier appui sur une manette XInput) : c'est
l'**écart déclaré du repli**, écrit au §13.1, que le jeu peut lire (`input.gamepad.status`).

### 3.11 La caméra lue au dernier instant (T-LAT-3, T-LAT-14)

Trois lectures, de la plus sûre à la plus tardive, et une reprojection en option.

1. **Au début de l'image** (`frame.md` §3.12, défaut d'un projet : la caméra active porte
   `LatePresented`) : la présentation tardive reçoit le dernier état publié, `InputSinceBoundary`
   et l'heure d'affichage visée, et rend la transformation affichée.
2. **Juste avant la soumission** (chemin `submit`, défaut) : un nœud exclusif du lot d'image,
   posé juste avant `SubmitTask`, relit `InputSinceBoundary`, rappelle la présentation tardive
   pour le seul **ensemble de verrou** (la caméra active par défaut, `present.late_latch.set`) et
   **réécrit** le bloc de la caméra de l'image dans l'anneau d'envoi de `gpu.md` (§3.8), avant
   la soumission : une écriture du processeur avant la soumission, permise sur les trois API.
   Cela demande que les passes nomment la caméra **par son adresse dans l'anneau**, jamais par
   une copie faite à l'enregistrement : une exigence pour `render-graph.md` et `renderer.md`
   (§13.6). Gain : la durée de l'enregistrement et de l'encodage sort de la latence de la
   caméra. Coût par image : un appel de la présentation tardive pour l'ensemble de verrou et
   l'écriture d'un bloc de caméra (de l'ordre de la centaine d'octets ; non mesuré,
   `bench/latence` le chiffre).
3. **À l'exécution par la carte graphique** (chemin `gpu`, T-LAT-3 : « un petit tampon que la
   carte lit à l'exécution »). Le producteur de la souris écrit, à chaque mouvement, ses sommes
   et leur heure dans une **boîte aux lettres** en mémoire visible de la carte ; un petit noyau en
   tête du travail GPU de l'image la lit, applique le **modèle de visée** déclaré par le jeu
   (lacet et tangage par unité de souris, butées), et tourne le bloc de la caméra avant les
   passes qui le lisent. Trois conditions, **non vérifiées aujourd'hui** sur aucune API, et le
   chemin ne se prend qu'une fois chacune lue par son lot (`presentation-L4`) : (a) une écriture
   du processeur faite **après** la soumission est vue par le travail qui commence ensuite
   (Vulkan, Direct3D 12, Metal en mémoire partagée) ; (b) une écriture concurrente d'une lecture
   du GPU donne une valeur fausse et non un comportement indéfini de l'API (même classe que la
   ligne « une image employée sur une autre file » de `gpu.md` §10) ; (c) son coût (B3). Le
   noyau demande un shader (`shaders-et-pipelines.md`). D'ici là, `present.late_latch.mode =
   auto` prend `submit`, et `present.path.list` dit pourquoi (`gpu_latch: rule_unverified`).
4. **La reprojection de rotation** (T-LAT-14, éteinte par défaut, `present.reprojection.mode =
   off`) : l'image est rendue avec une marge de bord (`present.reprojection.guard_band_permille`
   de la largeur), et la passe finale composée (`gpu.md` §3.20, chemin `compose`) la tourne de
   l'écart entre la rotation rendue et la dernière, lue par le fil de présentation juste avant
   `present`. **Rotation seule** : aucun décalage de position avec remplissage avant l'avis du
   conseil sur les brevets (T-NON-4, `etude-brevets-rendu.md`). Elle s'allume seulement si B3 la
   valide ; elle demande le chemin `compose` et son shader.

### 3.12 Le rythme des images

**L'horloge de présentation, par fenêtre** (`PacingClock`, qui réalise `PresentationClock` de
`frame.md` §4). Elle tient, pour la sortie de sa fenêtre :

| Ce que demande `frame.md` | Ce que rend `PacingClock` | D'où |
|---------------------------|---------------------------|------|
| `cadence()` : cadence nominale et plage variable | la cadence de l'écran de la fenêtre (§3.8), ou la cadence du limiteur si elle est plus basse ; la plage quand la fréquence variable est active | §3.8, limiteur ci-dessous |
| `next_target()` : l'heure d'affichage visée de l'image suivante | l'heure que donne le signal de l'écran (lien d'affichage : heure d'affichage estimée, A3, lue par `GpuSurface::link_update` dans `LinkUpdate::target_display`, §3.6 ; chorégraphe : heure attendue de la chronologie choisie, D1 ; `present_timing` : l'heure que nous visons, K1 ; DXGI : la dernière synchronisation lue plus le nombre de périodes, M5) ; sur le chemin de repli, la précédente plus la période | table des chemins, ligne `[clock]` |
| `last_gpu_end()` | la fin GPU de la dernière image, sur l'horloge étalonnée (`gpu.md` §3.21) | `gpu.md` |
| `last_presented()` | la dernière heure d'affichage rapportée, avec l'image qu'elle concerne | `gpu.md` §3.20 (`presented_times`) ; sous Metal, une heure d'affichage n'est connue qu'après qu'une image gardée l'a reçue, et elle est lue à `acquire`, `link_update` ou `present` : `presented_times()` rend l'historique déjà écrit, sans appel natif (`gpu.md` P149) ; avec `gpu.metal.presented_times = estimate`, les heures sont dites `Estimated` |
| `frame_generation()` | faux en P2 (la génération d'images arrive en P3, T-RND-11) | — |
| `may_follow_sim()` | vrai quand la fréquence variable est active et que le mode le permet (§3.13) | ci-dessous |

Un changement de cadence ou d'écran fait émettre `frame.cadence_changed` par le conducteur au
cycle suivant (`frame.md` §3.9).

**Le départ de l'image, au plus tard** (Q-5, `present.late_start.mode = auto`). Le fil de
présentation reçoit le signal de l'écran pour l'image suivante (§3.13), avec l'heure visée V et,
quand l'API la donne, l'échéance de rendu E (lien d'affichage : `targetTimestamp`, A3, rendue par
`link_update` dans `LinkUpdate::render_deadline` ;
chorégraphe : échéance de la chronologie, D1 ; ailleurs E = V moins `present.deadline_guard_permille`
de la période).
Il calcule

> départ = E − P − m,

où P est le **travail prévu** (préparation de l'image, temps GPU, appel de présentation), au
centile `present.predict.quantile_permille` des images des `present.predict.window_ms` dernières
millisecondes, tenu dans un histogramme fixe comme D dans `frame.md` §3.9 (temps constant, aucune
allocation), et m la marge du départ, `present.late_start.margin_us`.

**Le départ ne dépend pas d'un sommeil imprécis.** `frame.md` §3.5 a mesuré, sur la machine de
mesure et pour le conducteur, un retard de réveil d'environ un quart de l'attente (4,0 ms au p99 à
120 Hz) et, sous charge, un p99 de 9 à 24 ms qu'aucune marge active ne ramène. Le fil de
présentation n'est pas mesuré (B5), mais rien ne permet de supposer qu'il ferait mieux. D'où trois
règles :

1. **Là où la plateforme donne une échéance, le système réveille lui-même au bon moment.** Le
   signal de l'écran **est** le réveil : le système appelle le délégué du lien quand l'image doit
   partir pour l'heure visée (A3 : `targetTimestamp`, échéance de rendu), le délégué réveille le
   fil de présentation par `unpark`, et ce fil lit les deux heures par `link_update` (§3.6, « Le
   réveil du fil de présentation par le lien » ; `gpu.md` amendement 4, ligne 1) ; sa latence k
   règle combien d'images en avance ; le chorégraphe donne l'échéance de la chronologie choisie (D1) ;
   `present_timing` et la chaîne de composition laissent viser une heure d'affichage (K1, M3), ce
   qui retire le besoin de partir tard pour être à l'heure ; l'objet d'attente de DXGI se signale
   quand la file a de la place (M5). Sur ces chemins, le fil ne dort après le signal que si la
   règle 2 le permet.
2. **La marge du départ est tirée d'un fait lu, jamais d'un nombre de machine.**
   `present.late_start.margin_us = auto` vaut le **retard p99 mesuré du réveil de ce fil**, sur
   `present.predict.window_ms` (calibré au démarrage par `present.wait.calibration_samples`
   attentes hors de l'image, à la période de l'écran, puis tenu en glissant ; **un échantillon de
   retard n'est qu'un retour d'attente à son échéance ou après**, de retard « retour − échéance » :
   un retour avant l'échéance, avancé par le réveil du lien ou d'une autre source (§3.6), n'en est
   pas un et ne compte pas ; la calibration du démarrage se fait le lien en pause), diminué de ce que
   l'attente active retire (ci-dessous). Si « départ − maintenant » est plus petit que cette marge,
   dormir ne gagnerait rien que le retard ne reprenne : **l'image part tout de suite, au signal**.
   Sur la machine de mesure, d'après la mesure du conducteur, c'est le cas attendu sous charge : le
   départ tardif s'y réduit au calage sur le lien d'affichage (règle 1), ce qui ne fait manquer
   aucune image par la faute d'un sommeil.
3. **Là où seul le sommeil existe** (aucun signal lisible : le chemin de repli du minuteur, une
   sortie hors écran), le minuteur de repli du fil donne le signal à la cadence lue, et la même
   règle 2 s'applique : le fil ne dort jusqu'à un départ tardif que si sa précision mesurée le
   permet ; sinon l'image part au signal du minuteur, et `present.status` le dit
   (`late_start: at_signal (imprecise_wait)`). La cadence elle-même reste celle du minuteur, dont
   le retard se lit par les heures d'affichage et se compte (`missed_target`).

Puis le fil lève le drapeau « l'image peut partir » de sa sortie et réveille le conducteur
(`WakeHandle`). Avant, il publie l'heure de ce départ, que le fil des entrées brutes lit pour
caler sa lecture de XInput en repli sous Windows, ou celle de GameInput quand un seuil de réveil
est posé (pas par défaut) ou que sa poignée est déclarée bloquée (§3.9) ; si un outil de fabricant sert (§3.15), c'est lui qui appelle son sommeil (`gpu.md` F31, refusé sur
un worker de frame), et notre attente ne s'ajoute pas. `OutputStage::image_due` (`frame.md` §4) ne
rend une demande d'image que si ce drapeau est levé et que la borne des images en vol le permet ;
**il ne juge pas la nouveauté** : le conducteur la juge, et met l'étage au repos quand il n'y en a
pas (« Le repos de l'étage », ci-dessous). Le conducteur ne dort donc jamais sur un minuteur pour
une image quand un signal de l'écran existe : la précision de son attente ne touche plus le
rythme ; elle ne règle que le départ des pas, que le verrouillage de phase place D avant l'image.

**L'attente précise du fil de présentation** (T-LAT-4, R10), quand la règle 2 la permet. Deux
temps : un sommeil jusqu'à « départ − marge active », puis une attente active jusqu'au départ
(sous Apple, ce sommeil est un `park_timeout` comme les autres : à chaque retour, le fil relit le
puits du lien avant de se rendormir, §3.6). La
marge active vient de la **précision mesurée** de l'attente sur ce fil (retard p99 sur une fenêtre
glissante, comme `ConductorWaiter::precision` de `frame.md` §3.16 point 7 ; un retour avancé par
un réveil n'y compte pas, règle 2) :
`present.wait.spin_margin_us` vaut `auto`, qui la prend, **bornée** pour que l'attente active ne
coûte pas plus de `present.wait.spin_budget_permille` d'un cœur à la cadence courante ; hors budget,
la marge active est réduite, le retard qui reste entre dans la marge du départ (règle 2), et
`present.status` le dit. **Pourquoi `auto` reste défendable** face au résultat de `frame.md` (« aucune
marge active ne suffit » sous charge) : l'attente active n'est jamais la garantie du départ ; elle
ne sert que là où le retard mesuré de ce fil est assez étroit pour qu'une marge dans le budget en
couvre le p99, et sinon la règle 2 fait partir l'image au signal ; sur la machine de mesure, B5
dira laquelle des deux voies `auto` prend. Aucune valeur magique. Par plateforme : table des
chemins, ligne `[precise_wait]`.

**La borne des images en vol** (T-LAT-2, EX-1, Q-1). k = `present.images_in_flight`, 1 ou 2, et
au plus `gpu.images_in_flight_capacity` − 1 (`gpu.md` §9). L'image N + k ne démarre pas tant que
le compteur GPU de l'image N n'est pas atteint : la présentation lit `GpuDevice::completed` dans
`image_due`, et quand il manque, demande au fil de veille de `gpu.md` de réveiller le conducteur à
cette valeur (`arm_wake`) ; **jamais d'attente**. En `auto`, k vaut 1 quand le travail prévu du
processeur et celui de la carte graphique **ensemble** tiennent dans
`present.in_flight.auto_budget_permille` de la période (la règle de DXGI : une image quand les
deux font moins d'une image à eux deux, M5/S4), 2 sinon, avec une hystérésis de
`present.in_flight.hysteresis_ms` (une durée, pas un nombre d'images, pour que la bascule ne
dépende pas de la cadence). Chaque plateforme reçoit aussi k en propre : `preferredFrameLatency`
du lien d'affichage, latence maximale de l'objet d'attente de DXGI, attente de la présentation
N − k sous Vulkan (table des chemins, ligne `[in_flight]` ; offerts par `gpu.md` §3.20,
amendement 1 lignes 11 à 13).

**La borne compte aussi les avis non traités.** Une image soumise mais pas encore présentée par
le fil de présentation (son avis « image soumise » est encore dans l'anneau du fil) compte parmi
les k images en vol : `image_due` ne rend une image que si les avis en attente sont moins de k.
L'anneau des avis a `gpu.images_in_flight_capacity` places, au moins k + 1 : **il ne peut pas
être plein** par construction, même quand le fil de présentation prend du retard (deux
acquisitions bornées de suite) ; le retard du fil arrête le départ d'images neuves au lieu de
remplir l'anneau. Si `image_submitted` échouait malgré tout (un défaut), l'image n'est pas
présentée, se compte `Lost(NoticeRingFull)` et se dit ; l'essai
`notice_ring_never_fills_when_present_thread_lags` le vérifie.

**Le retard par défaut, en images** (EX-1), mode `fifo_paced`, entrée lue au début de l'image :

| Images en vol | Du début de l'image (lecture de l'entrée) à l'affichage | Le moteur étudié, par défaut (spec §6.2) |
|---------------|----------------------------------------------------------|------------------------------------------|
| 1 | le travail prévu plus la marge : **moins d'une période** quand le travail tient (le départ est calculé pour cela) | une image de rendu, jusqu'à deux images de recouvrement, et la file de présentation (trois images) quand la carte graphique limite |
| 2 | au plus deux périodes | idem |

**Le limiteur** (`present.cap_hz`, vide par défaut). Il ne dort pas : il **choisit la cadence
visée**, que le signal de l'écran rythme ensuite.

- **Écran à cadence fixe** : la cadence visée est la cadence de l'écran divisée par l'entier m le
  plus petit qui la ramène sous le plafond (« pas de rendu entier du taux de l'écran », DEC-158) :
  aucune image ne bat contre la synchronisation (CL-2, LAT-F6) ; m se lit dans `present.status`.
- **Écran à fréquence variable** : la cadence visée est le plus petit du plafond et du haut de la
  plage **moins une marge** (T-LAT-11) : `present.vrr.cap_margin_us` vaut `auto`, qui prend le
  retard p99 mesuré des présentations sur leur heure visée, pour que l'image n'arrive jamais
  au-delà du haut de la plage, où la file du pilote ajouterait de la latence (étude, S18, résumés
  seulement). Le pilote ne vise jamais sous le bas de la plage ; si le travail l'y pousse, l'écran
  répète l'image comme il le fait de lui-même, et cela se compte.
- **`follow_sim`** (T-CPU-21) : sur un écran à fréquence variable, quand `may_follow_sim` est vrai,
  le mode `auto` de `frame.md` peut faire partir l'image dès que le pas est publié. Le défaut de ce
  cas se décide **par la mesure** (TM-P1, §13.2), sur B7 de `frame.md` (`bench/frame-pipeline`,
  « allure ») et `bench/pacing` : d'ici là, `auto` le prend quand l'horloge le permet, comme
  `frame.md` l'écrit.

**Quand une image manque** (ce que voit le joueur). Une image qui ne finit pas avant son échéance
s'affiche à la synchronisation suivante : sur un écran fixe, l'image précédente reste une période
de plus (une saccade d'une période, comptée `missed_target`, avec son retard) ; sur un écran à
fréquence variable, l'écran attend jusqu'au haut de son intervalle, puis répète. Le pilote **ne
rattrape jamais** par deux images pour une même échéance : il repart sur l'échéance suivante ; la
simulation n'en est pas touchée (elle n'attend jamais le rendu) ; D suit la mesure (`frame.md`
§3.9). Des manques répétés font passer `auto` à deux images en vol, par l'hystérésis.

**Ce que coûte une bascule d'`auto`, et son suivi.** Passer de une à deux images en vol (ou
l'inverse) règle k sur chaque plateforme (§3.12, « La borne des images en vol ») ; sous Apple,
c'est la latence du lien d'affichage, réglée par `DisplayLinkControl::set_latency` (1 ou 2 images,
`APPLE_LINK_LATENCY_FRAMES`) sur le fil principal, **sans prêt de la surface et sans image perdue**
(`gpu.md` amendement 3, ligne 1) ; la nouvelle latence prend effet à la mise à jour suivante du lien. Coût : une
demande au fil principal par bascule, au plus deux par seconde (`present.in_flight.hysteresis_ms`),
rien par image. **Suivi** : `bench/pacing` (C-6) relève les intervalles affichés autour de chaque
événement `present.in_flight_changed`, et une saccade qui suivrait une bascule se voit et se compte
à part (`present.in_flight_switch_slips`).

**Ce qui compte comme « quelque chose de neuf à montrer »**, et **une seule route pour la
demande d'image du système**. **Ce qui est neuf se décide au conducteur, à un seul endroit**
(`frame.md` amendement 22 point 2, à partir du critère de `conductor/cycle.rs`) : une demande
(`redraw`), une piste montrée éveillée, un instant affiché qui n'a pas rejoint le dernier pas
publié **qui a changé quelque chose** (`frame.md` amendement 22 point 10 (b) : une piste éveillée qui
ne change rien de publié ne fait plus dessiner), une entrée pour l'image, une activité de sortie tenue
(`OutputActivity`). `image_due` de `PresentStage` ne juge pas la nouveauté : **tant que son signal
tourne**, il rend une demande d'image à **chaque** rafraîchissement que l'écran et la borne des images
en vol permettent, et le conducteur ne la lance que s'il y a du neuf (amendement 10) ; au premier refus
faute de neuf, le conducteur met l'étage au repos et le signal s'arrête (« Le repos de l'étage »,
ci-dessous, amendement 11). Un jeu à 120 pas par seconde sur un écran à 240 Hz dessine donc à 240. La route est **celle de `frame.md`**, écrite par son amendement 13, point 91 (la
demande de ce design, tenue ; lot `frame-demande-image`), et aucune autre :

1. **Qui demande, et par quel appel.** `frame.md` tient la table des demandes (`ImageRequests` :
   un mot de résumé et une case par étage de sortie, réservées à `add_output_stage`) et donne une
   poignée `ImageRequestHandle` (`Send + Sync`, clonable, possession partagée d'infrastructure,
   prise hors de l'image par `FrameConductor::image_requests`, à l'installation) aux modules qui
   demandent. **Qui la tient** : le module `window` (pour ses demandes du fil principal), et chaque
   fil de présentation, qui en reçoit une copie à sa création (pour une surface recréée) ; le
   module `gpu` tient la sienne (`gpu.md` §3.8). **Quand elle manque** (un hôte sans boucle, un
   essai) : rien n'est demandé, et l'image vient au pas neuf suivant, comme `gpu.md` le dit pour
   la sienne :
   - **la fenêtre** (ce design) : `request(stage)` pour **son** étage (`stage` : l'`OutputId` que
     rend `add_output_stage`), depuis le fil principal (une
     exposition après une occultation, un changement de taille ou d'échelle, un changement d'écran)
     ou depuis le fil de présentation (une surface recréée) ;
   - **la carte graphique** (`gpu.md`, amendement 2, ligne 11, et amendement 3, ligne 5) :
     `ImageRequestHandle::request_all()`, appelée par `gpu-L3` depuis le point de service qui a
     rendu prête une ressource, **au plus une fois par point de service** ;
   - **la présentation elle-même** (amendement 10) : `request(stage)` à chaque changement de
     cadence (`frame.cadence_changed`), d'espace de couleur ou de réserve de luminosité HDR, et
     quand un réglage de portée `output` change ;
   - `frame.output.redraw` (`on_demand` par défaut pour tout hôte, éditeur et jeu, `frame.md`
     amendement 22) se relit dans `image_done` (les copies de ses réglages) ; il ne passe pas par
     cette route.
2. **Comment elle arrive à l'étage.** Chaque appel lève la case (ou toutes, pour `request_all`) et
   le mot de résumé, puis réveille le conducteur (`WakeHandle`). Le conducteur lit **le mot de
   résumé, une lecture atomique par cycle** (aucune par étage ni par image quand personne ne
   demande) ; s'il est levé, il le baisse, puis appelle `system_image_requested()` une fois sur
   chaque étage dont la case est levée, avant `image_due`.
3. **Ce que fait `PresentStage`.** `system_image_requested()` lève un booléen à lui (`&mut self`,
   aucune atomique) ; le `redraw` de ses copies de réglages fait de même ; `image_due` rend alors
   une demande d'image avec `redraw` vrai (le champ que `ImageRequest` porte déjà), et baisse le
   booléen. **Au plus une image par étage entre deux images**, quelles que soient la source et le
   nombre de demandes arrivées entre-temps ; et, du côté de la carte, au plus une demande par point
   de service : les deux règles tiennent ensemble, la seconde ne fait jamais plus d'une image par
   étage. Une demande arrivée pendant une recréation ou un prêt de la surface se fond dans la même
   image. Au repos, une demande non datée, comme tout neuf, fait sortir l'étage du repos par le
   conducteur (`rest(false)`), qui relance le signal de l'écran ; une demande datée
   (`system_image_requested_at`) est servie à son heure, sans sortir l'étage du repos (« Le repos de
   l'étage », ci-dessous).

Coût : rien quand personne ne demande, sauf la lecture du mot de résumé par cycle du conducteur ;
par demande, une écriture atomique, un réveil, un appel par étage visé. Essai
`system_image_requests_coalesce_into_one_image` (trois sources, dont `request_all`, entre deux
images : une seule image par étage).

**Quand rien ne change** (D16, Q-9, C-5). Sans neuf, le conducteur ne lance aucune image : aucune
préparation, aucune soumission, aucune présentation ; sous FIFO l'écran garde la dernière image,
sous fréquence variable il attend. Au premier refus, il met l'étage **au repos**, le signal s'arrête,
et `image_due` ne rend plus rien, faute de signal (« Le repos de l'étage », ci-dessous). Une fenêtre
occultée, réduite ou cachée n'a aucune image due (`present.occluded_policy = pause`) ; tout hôte, jeu
compris, redessine à la demande par défaut (`frame.output.redraw = on_demand`, `frame.md` §3.17 point 8
et amendement 22). Le fil de présentation, lui, ne se réveille alors que sur ses signaux : le lien
d'affichage et le chorégraphe sont **mis en pause** quand l'étage est au repos ou la fenêtre occultée
(A3 : `isPaused`, par `DisplayLinkControl::set_paused` sur le fil principal, sans prêt de la surface,
§3.6 ; D1 : on ne poste pas de rappel), pour qu'une scène immobile ne réveille personne. Ce qui se
réveille encore au repos, et pourquoi, est la table « Les réveils au repos » du §6 ; tout le reste dort.

**Le repos de l'étage : qui l'y met, qui l'en sort, par quel signal** (amendement 11 ; la part du
conducteur est `frame.md` amendement 22 point 10 (a)).
1. **Le conducteur décide seul.** Il juge le neuf ; quand il refuse faute de neuf une image que
   `image_due` rendait due, il appelle une fois `PresentStage::rest(true)` ; au premier neuf qu'il voit
   pour un étage au repos (un pas publié qui a changé quelque chose pour une piste montrée, une entrée
   pour l'image, une demande non datée, une activité tenue), il appelle `rest(false)`. Tout neuf passe
   par lui : ce qui naît sur un autre fil arrive par la route de la demande (ci-dessus), qui le
   réveille ; ce qui naît chez lui (un pas publié après qu'une entrée ou une échéance a réveillé la
   piste) y est vu au cycle même. L'étage n'a donc jamais à deviner un neuf qui ne serait pas une
   demande.
2. **L'étage tient un état voulu, une seule écriture à la fois.** `PresentStage` (sur le fil du
   conducteur) écrit dans le **mot d'état** de sa sortie, atomique : au repos ou non, et l'heure
   datée attendue la plus proche ; puis réveille le fil de présentation (`unpark`). Le fil relit le mot
   après chaque retour d'attente. L'état du signal en découle : `running` si l'étage n'est pas au repos
   et la fenêtre visible ; `dated` si l'étage est au repos avec une heure attendue ; `paused` sinon.
   **À `rest(true)`, l'étage baisse aussi le drapeau « l'image peut partir »** de sa sortie, et le
   fil, à sa relecture du mot, oublie la dernière mise à jour du signal reçue (sous Apple, celle du
   lien d'affichage ; ailleurs, l'échéance qu'il visait) : la première image après le repos attend
   le signal repris et un départ calculé sur lui, jamais un drapeau levé avant la pause ni une heure
   du lien d'avant ; **une heure datée tenue n'est jamais retirée par `rest(true)`** : l'étage la
   garde, et son signal reste en `dated` (`frame.md` amendement 22 point 13) (amendement 12, point 23 ; `frame.md` amendement 22 point 10 (a) ; essai
   `first_image_after_rest_within_one_period`, qui pose un drapeau levé juste avant la pause et
   vérifie que la première image part sur le signal repris).
3. **Le fil applique, le fil principal pose.** En `running`, le fil lève le drapeau de départ à chaque
   signal, comme avant. En `dated`, le signal tourne, mais le fil ne lève le drapeau et ne réveille le
   conducteur qu'au rafraîchissement dû (ci-dessous) : pendant une vidéo, seul le fil de présentation
   se réveille à chaque rafraîchissement, le conducteur seulement aux images dues. En `paused`, le fil
   arrête son signal (sous Apple, une demande au fil principal, qui pose `set_paused` ; ailleurs, il
   n'arme plus son attente du rafraîchissement) et se gare **sans délai**, jusqu'à un `unpark`. Sous
   Apple, le fil principal ne reçoit pas des bascules : il lit, au moment d'appliquer, **le mot d'état
   le plus récent** et pose ce qu'il dit.
4. **Aucun réveil perdu, aucun neuf figé.** Les décisions viennent toutes du conducteur, dans l'ordre
   de ses cycles ; le mot garde la dernière ; le fil est réveillé après chaque écriture et relit après
   chaque retour ; le fil principal applique l'état le plus récent. Un neuf qui arrive pendant que la
   pause se pose fait écrire « pas au repos » et demander une application de plus : la pause posée en
   retard est défaite à cette application ; l'image part au rafraîchissement qui suit la reprise.
5. **Coût.** Au repos : rien (le conducteur dort, le fil est garé sans délai, le lien en pause).
   À chaque passage : un appel, une écriture atomique, un `unpark`, et sous Apple une demande au fil
   principal. La reprise réelle passe par le fil principal puis par le prochain rappel du lien : son
   délai est `[à vérifier : B6, « première image après repos »]` (`frame.md` amendement 22 point 4).

**L'image d'une heure donnée** (`frame.md` amendement 22 point 10 (c) ; une vidéo, un curseur qui
clignote). `PresentStage::system_image_requested_at(display_at)` garde l'heure la plus proche, dans son
état et dans le mot d'état. Le rafraîchissement dû est **le premier dont l'heure d'affichage visée V
vérifie V ≥ display_at − la moitié de la période** : `image_due` y rend une demande avec `redraw`, et
l'heure est consommée ; l'erreur est d'au plus une demi-période, et l'image ne part qu'une fois. Le
producteur repose l'heure de sa prochaine image à chaque image qu'il prépare ; aucune file ici.
Essai `video_frames_shown_at_their_display_time` (§12).

**La résolution dynamique et la boucle de mesure** (EX-8). Ce design ne règle aucune résolution ;
il publie, pour chaque image, son temps GPU **et** l'image à laquelle il appartient, avec son
retard en images : la boucle de P3 connaît donc le retard de sa mesure et n'oscille pas faute de
le savoir.

### 3.13 La présentation

**La boucle du fil de présentation**, une par sortie qui a une surface :

1. attendre, borné, l'un de : le signal de l'écran, l'avis « image N soumise », une demande
   (recréer, détruire, changer de mode), l'arrêt ; sous Apple, par l'entrelacement « regarder puis
   dormir » du §3.6 (`link_update`, les autres sources, `park_timeout`), chaque écrivain faisant
   `unpark` après son écriture ;
2. sur le signal de l'écran : mettre à jour l'horloge (§3.12), calculer le départ, attendre
   précisément s'il le faut, lever le drapeau et réveiller le conducteur ;
3. sur « image N soumise » (un avis poussé par un nœud exclusif placé après `SubmitTask` dans le
   lot d'image, qui ne fait que pousser un enregistrement de taille fixe dans l'anneau du fil et
   le réveiller) : prendre l'image de la chaîne (acquisition bornée, ou, sous Metal, l'image que
   `link_update` a tenue, rendue par `acquire` sans attente), appeler
   `GpuSurface::present(output, image, compose, target)` (`gpu.md` §4), avec l'heure visée là où
   le chemin la porte, et **jamais tant qu'un lien sert la surface** : `target` est alors vide,
   toujours, quelle que soit l'origine de l'image, lien en pause compris. La règle est celle de
   `gpu.md` (§3.20 demande 2, « Jamais une présentation à une heure tant qu'un lien sert la
   surface » ; P158 ; amendement 4, ligne 2), d'après la fiche d'Apple lue le 2026-11-28 (A6 :
   une présentation qui vise une heure, employée avec le lien, provoque une assertion) ; la
   frontière la garde : `present` refuse avant l'appel natif, par
   `gpu.surface.target_time_with_link`, et **tient l'image**. **Ce que fait ce design si elle
   refuse** (un défaut de ce design, jamais un chemin) : le refus est compté
   (`target_time_refused`, dans `present.status`) et écrit au journal au niveau `error`, puis
   l'image tenue est présentée tout de suite par un second appel, sans heure, dans le même tour :
   aucune image perdue, une saccade au plus. Une image d'une autre surface ou d'une chaîne
   recréée est refusée par `gpu.stale_handle` (une génération qui ne correspond pas, `gpu.md`
   amendement 5, ligne 11) : la possession ne le permet pas ici, c'est donc un défaut, compté
   `Lost(RejectedByApi)` et écrit au journal au niveau `error`. Essai de ce côté :
   `present_passes_no_target_time_while_a_link_serves` ; celui de la frontière,
   `display_link_image_is_never_presented_at_a_time`, est à `metal-pont-L1` ; écrire les marqueurs ;
   lire les heures d'affichage et les comptes de la surface ;
4. sur une demande de recréation : recréer hors de l'image (`gpu.md` §3.20) ; sur « détruire » :
   détruire la surface (sous Apple, la prêter sans retour au fil principal, qui la détruit, §3.6),
   rendre son porteur de fenêtre, confirmer au fil principal (§3.7).

Les fronts entre ces étapes sont des mots atomiques et un anneau à un écrivain par source ;
aucune n'alloue ; aucun verrou.

**Le mode, choisi par capacité** (T-LAT-1 amendé par DEC-158, EX-4). `present.mode = auto` prend,
dans cet ordre, le premier que la surface porte :

| Mode | Ce qu'il est | Pris par `auto` quand |
|------|--------------|-----------------------|
| `fifo_paced` | synchronisation verticale vraie, rythmée par **notre** pilote sur le signal réel de l'écran, avec l'heure visée là où l'API la prend, jamais tant qu'un lien d'affichage de Metal sert la surface (A6, `gpu.surface.target_time_with_link`) (Vulkan : FIFO « le plus récent prêt » quand l'heure visée sert, K4) | un signal de l'écran est lisible (table des chemins, ligne `[clock]`) : **le défaut** |
| `mailbox` | la plus récente image remplace la précédente, sans déchirure | aucun signal lisible et l'API l'offre : **repli visible** (`present.status` dit pourquoi) |
| `fifo` | synchronisation verticale, rythmée par le minuteur de repli | ni signal ni `mailbox` |
| `immediate` | sans synchronisation, avec déchirure | **seulement s'il est choisi**, ou exigé par la fréquence variable sous Windows (S6 : intervalle 0 et déchirure permise, l'écran à fréquence variable ne déchire pas dans sa plage) |

Le mode **effectif** et sa raison se lisent par `present.status` ; un changement de mode n'est
jamais silencieux (événement `present.mode_changed`, avec la raison ; CL-12, LAT-F13 : aucun état
du jeu ne force un mode). Sous Vulkan, un changement de mode se fait sans recréer la chaîne là
où la maintenance des chaînes est lue (K3), sinon par une recréation hors de l'image.

**L'acquisition et les trois chemins de `gpu.md`.** L'image de la chaîne se prend **au dernier
moment**, sur le fil de présentation, après la soumission du rendu de l'image dans l'image de
sortie du moteur. Chemin par défaut : `compose` dès qu'une passe finale existe, `copy` pour le
premier aperçu (sans shader, `gpu.md` §3.20) ; `direct` n'est pris que si on le force
(`gpu.surface.final_copy`), parce qu'il acquiert l'image **avant** le rendu, à l'opposé de « au
dernier moment ». Sous Metal, deux voies, choisies par `present.path.force[metal_drawable]` :
l'image **donnée par le lien d'affichage** (A3 : `CAMetalDisplayLink.Update.drawable`), voie
principale ; une image donnée et non présentée est **tenue** par la surface et reprise à la mise
à jour suivante (`gpu.md` §3.20, demande 2 acceptée ; ce que Metal en ferait autrement n'est pas
vérifié, P157, lot `metal-L1`) ; sinon le lien ne sert que de signal et l'image s'acquiert,
bornée (`gpu.md` §3.20). **Dans les deux voies, aucune heure visée** : le lien sert la surface
(la même règle que la ligne `[target_time]` du §3.5 et le pas 3 ci-dessus ; A6, `gpu.md` P158).

**Toutes les attentes, et leur borne** (EX-5, Q-7, LAT-F7). Chaque borne est un réglage dérivé
de la période de l'écran lue, jamais une durée en dur :

| Attente | Fil | Borne | Au-delà |
|---------|-----|-------|---------|
| le signal de l'écran | présentation | `present.signal_timeout_periods` périodes | l'image part sur le minuteur de repli ; compté (`signal_missed`) ; après `present.signal_fallback_after` manques de suite, la sortie passe au chemin de repli, visible (`present.mode_changed`), et y retourne quand le signal revient |
| l'acquisition (Metal ; Vulkan à délai nul ; DXGI déjà prête) | présentation | `present.acquire_timeout_periods` périodes ; **sous Metal, ce délai est ignoré** (Metal n'en laisse donner aucun) : la borne est celle de la couche, une seconde (`allowsNextDrawableTimeout`), mesurée et comptée par la frontière, dite par `gpu.surface.list` ; avec un lien qui donne l'image (voie principale), `acquire` rend l'image tenue sans attendre ; sur la voie « le lien ne sert que de signal », l'acquisition attend au plus la borne de la couche (`gpu.md` amendement 5, ligne 8) | l'image n'est pas présentée : comptée `skipped` (raison `acquire_timeout`) ; l'image de sortie suivante la remplace ; rien n'est tenu par la présentation (`gpu.md` §3.20) |
| la fin d'une présentation N − k (Vulkan) | présentation | `present.present_wait_timeout_periods` périodes | comptée (`present_wait_overrun`) ; l'heure d'affichage de N − k est dite estimée ; un manque répété marque la surface « peut-être occultée » (Wayland ne le dit pas, W5) |
| l'attente précise du départ | présentation | au plus jusqu'au départ, une période au plus ; sous Apple, chaque retour de son `park_timeout` relit le puits du lien (§3.6) | — |
| la destruction de la surface avant de rendre la main au système | principal | aucune coupure (§3.7) ; avertissement à `window.surface_release_warn_ms` | dit (`window.surface_release_slow`) |
| la création d'une surface sur une fenêtre dont l'ancienne surface n'est pas encore remise ou pas encore détruite (toutes les plateformes ; §3.7, « Jamais deux surfaces sur une fenêtre ») | présentation (le fil neuf) | réveillé par celui qui rend la case « aucune surface » ; filet : `park_timeout` jusqu'à `window.surface_release_warn_ms`, puis l'avertissement, et l'attente reprend sans coupure ; le jeton d'arrêt du fil neuf l'en sort ; aucune reprise consommée | dit (`window.surface_release_slow`) ; sous Apple, le fil neuf attend de même ; le fil principal n'attend rien |
| l'arrêt de `present` | lot de service (S3, `core.md`) | **aucune attente** : il lève les jetons d'arrêt et rend la main (§3.7) | — ; sous iOS, à l'arrêt du moteur, le rappel de sortie, sur le fil principal, attend les tours bornés des fils de présentation, avec le même avertissement |
| l'événement suivant de gilrs | manettes | `input.pad.idle_wait_ms` | rien : le fil relit son jeton d'arrêt et reprend |
| l'appel de présentation lui-même (`present` de `gpu.md`) | présentation | aucune borne à nous : un appel du système ; sous le FIFO de Mesa, il peut bloquer (non vérifié, §13.2) ; aucune page lue ne borne sa durée | **non borné, compté et dit** : sa durée est dans les marqueurs (appel de présentation, début et fin) ; au-delà d'une période, compté (`present.present_call_slow`) et dit par `present.wait_overrun` ; il n'arrête aucun fil de l'image |
| le travail de GameInput (Windows ; amendement 12) : `Dispatch`, puis le parcours des lectures neuves | entrées brutes | une tranche de `Dispatch` par passage, visée `input.gameinput.dispatch_quota_us`, sans garantie (GI12) ; s'il reste du travail, la boucle repasse sans attendre (`Rearm::Again`), après avoir lu ses messages avec un délai nul : aucune attente entre deux tranches, et les messages jamais plus d'une tranche en retard (§3.9) ; le parcours lit au plus les lectures arrivées (une demi-seconde par appareil, GI7) | sa durée se compte au-delà d'une période de pas (`input.pad_read_slow`) ; elle n'arrête aucun fil de l'image ; B6 |
| la lecture de XInput (Windows, en repli) | entrées brutes | aucune borne à nous : un appel du système sans délai ; la documentation lue n'en dit pas la durée | sa durée se compte au-delà d'une période de pas (`input.pad_read_slow`) ; elle n'arrête aucun fil de l'image ; B6 |
| le sommeil de l'outil du fabricant | présentation | celle de l'outil (`gpu.md` F31) ; il remplace notre attente, il ne s'y ajoute pas | dit par `vendor_latency.status` |
| le prêt de la surface au fil principal (Apple : création, taille, échelle, destruction) | présentation | **aucune attente** : le fil reprend sa boucle bornée ; l'avis de l'image soumise reste dans l'anneau, et l'image part au retour de la surface (§3.6) | compté (`present.loan_delayed`) ; une taille changée sur le chemin `copy` : `Lost(Recreating)` |

**Les images perdues, comptées par raison** (EX-15, LAT-F16, T-LAT-15), par sortie : images
**rendues** (lancées par le conducteur), **présentées**, **affichées** (heure rapportée), et pour
celles qui ne l'ont pas été : sautée faute de réserve (`gpu.md` §3.10), acquisition expirée,
fenêtre occultée, surface en recréation (et, sur le chemin `copy`, une image rendue à l'ancienne taille), avis non reçu (un
défaut, ci-dessus), refusée par l'API (`gpu.md` §3.20), remplacée sans être
montrée (MAILBOX, ou attente de présentation de Vulkan qui le dit, K2), affichée après son heure
(`missed_target`, avec le retard). Aucune image n'est rendue « dans le vide » comme dans le moteur
étudié (CL-15) : une image qui ne peut pas être présentée n'est pas rendue (sautée au début, faute
d'image à venir) ou l'est et se compte.

**L'occultation.** winit la signale sous macOS et iOS (W5) ; sous Windows, la réduction donne une
taille nulle (non vérifié, §3.7), l'horloge du compositeur rend « occultée » quand l'écran est éteint
(M4), et le statut d'une présentation de DXGI peut le dire (`gpu.md` §3.20, demande 3 acceptée, non vérifié) ;
sous Wayland, rien ne la dit :
les attentes de présentation dépassées la font soupçonner ; sous Android, la surface est retirée
(§3.7). Une sortie occultée n'a aucune image due ; elle reprend au premier signal de l'écran
après le retour.

**Les profils de sortie HDR** (T-LAT-12, R7, part de P2). Quatre profils : `sdr`,
`extended_linear` (scRGB sous Windows, EDR sous Apple : flottants de 16 bits, linéaires),
`hdr10_pq` (BT.2020, PQ, 10 bits), `hlg`. `present.hdr.profile = auto` prend le profil que
**l'écran de la fenêtre** porte et que le système a allumé (macOS : marge EDR courante au-dessus
de 1, A1 ; Windows : espace de couleur avancé de la sortie, par `gpu.md` ; Vulkan : espaces de la
chaîne), **et que la surface sait donner**, sinon `sdr`, dit. Sous Apple, la couche porte un espace
de couleur (`gpu.md` amendement 5, ligne 14) : sRGB, Display P3 et sRGB étendu sous macOS ; sRGB
linéaire étendu, PQ et HLG par la lecture de leur nom (P191), et les six sous iOS ; d'ici le lot qui
code la lecture de P191 (`metal-pont-L1`, seconde partie), les métadonnées HDR10 et HLG sont refusées (`gpu.path_blocked`, P112) : `auto` ne prend
alors ni `hdr10_pq` ni `hlg` sous Apple, et `present.path.list` dit pourquoi ; le profil `sdr` y
pose sRGB, que le système convertit pour l'écran, et non plus une couche sans gestion des couleurs. Le profil se relit à chaque changement d'écran ou de marge, et la
surface se reconfigure hors de l'image (`configure`, et `set_hdr_metadata` pour les
métadonnées HDR, `gpu.md` F21), sans redémarrer. Le **blanc de papier**
(`present.hdr.paper_white_nits`) vaut la valeur du système quand elle se lit, sinon 203 cd/m²,
le blanc de référence de BT.2408 (H1), et se règle par le joueur ; l'**écran de calibration** que
DEC-158 et T-LAT-12 demandent (une mire où le joueur choisit son blanc) est une interface, portée
par `interface-de-jeu.md` (P3b, demande au §13.6) : il écrit ce même réglage par
`setting.user.set`, et ce design n'a rien d'autre à offrir pour lui. **Le contrat de la passe
finale** (chemin `compose`), que `shaders-et-pipelines.md` compile et `image-finale.md` (P3c)
remplit : elle lit l'image de sortie en lumière linéaire, en flottants ; elle reçoit le profil, le
pic lu de l'écran et le blanc de papier ; elle applique la tonalité, le passage de gamut et la
fonction de transfert du profil, puis compose l'interface au blanc de papier ; toutes ses
variantes (une par profil) sont compilées au chargement (C-3). En P2, le premier aperçu passe par
`copy` en SDR ; le chemin `extended_linear` est vérifié à l'écran de la machine de mesure par
`examples/p2-fenetre` dès que la passe existe.

**La barrière de présentation d'une grappe** (T-PV-4, T-PV-5) : écrite comme capacité, bloquée et
visible sans le matériel ; son usage est à P9c.

### 3.14 La latence mesurée : marqueurs, erreur d'animation, sources de saccade

**Un enregistrement par image** (`ImageMarkers`, taille fixe), dans un anneau par sortie de
`present.markers.records` enregistrements (dérivé de `present.markers.history_ms` et de la cadence
la plus haute lue). Chaque champ a **un seul écrivain**, qui l'écrit par une écriture atomique ;
l'enregistrement est **complet** quand l'heure d'affichage (ou la raison de sa perte) est
écrite, et seuls les enregistrements complets se lisent (un numéro de séquence le garde).
**Un écrivain en retard n'écrit jamais dans la case d'une autre image** : les temps GPU, par
exemple, reviennent par l'anneau de lecture plusieurs images plus tard, quand la case a pu être
réemployée. Chaque champ a donc à côté de lui le numéro de l'image qui l'a écrit (32 bits bas),
écrit **après** la valeur ; l'écrivain lit le numéro de l'image de la case avant d'écrire et
n'écrit pas s'il a changé, et le lecteur ne prend un champ que si son numéro est celui de
l'enregistrement : une valeur arrivée trop tard se perd et se compte
(`present.marker_late_dropped`), jamais elle ne se mêle à une autre image. Essai
`late_marker_never_lands_in_a_reused_slot`.

**Les jalons du jeu** (spec §16, « poser un jalon de latence à soi »). Un jeu nomme ses jalons
(« visée prise », « tir envoyé ») ; chacun se pose par `present.milestone.add` (ou par l'appel
qu'elle enveloppe, `ImageMarkers::milestone`, depuis le code du jeu sur un worker de frame : une
écriture atomique, aucune allocation). Un jalon porte son nom (au plus `present.milestones.max`
noms, réservés à la première pose, au-delà : refus nommé `present.milestone_table_full`), l'heure
et le numéro de l'image ; il s'écrit dans un anneau à côté des marqueurs, de
`present.markers.records` × `present.milestones.per_image` entrées, et se lit avec eux par
`present.latency.read`. Au-delà de `present.milestones.per_image` jalons pour une image, le jalon
se compte (`present.milestone_dropped`) et ne s'écrit pas. L'énumération des marqueurs de
`frame.md` reste fermée : les jalons du jeu ne vont pas aux outils des fabricants, qui ne
connaissent que leurs propres points.

| Champ | Écrit par |
|-------|-----------|
| numéro de l'image, sortie, pas montré | le premier nœud du lot d'image |
| heure de la plus récente entrée consommée par la frontière du pas montré, sa source d'heure, le numéro de l'injection qu'elle porte s'il y en a une | la frontière (relevé publié) |
| heure de la plus récente entrée lue au début de l'image, puis à la soumission | les deux lectures du §3.11 |
| début et fin de la simulation du pas montré | `frame.md` (`PacingMarkers`) |
| début et fin de la préparation de l'image, soumission | le lot d'image |
| début et fin GPU | `gpu.md` §3.21, à leur retour par l'anneau de lecture |
| signal de l'écran reçu, départ calculé, départ réel, heure visée | le fil de présentation |
| acquisition (durée), appel de présentation (début, fin) | le fil de présentation |
| heure d'affichage rapportée, ou estimée (drapeau), ou la raison de la perte | le fil de présentation |

**La latence d'une image**, pour chaque genre de lecture : heure d'affichage moins heure de la
plus récente entrée qui l'a changée. **L'erreur d'animation** (C-6, étude S29b) : pour deux images
affichées qui se suivent, l'écart entre l'avance de l'instant simulé montré et l'avance de l'heure
d'affichage ; une image affichée au bon rythme mais avec un instant simulé faux se voit ainsi, ce
qu'un nombre d'images par seconde cache. Les deux se calculent sur l'enregistrement complet, sans
outil extérieur. `present.latency.read` rend les enregistrements, `present.latency.get` leurs
centiles par mode et par genre d'entrée, `present.latency.export` les écrit dans un fichier (CSV,
et sous Windows un fichier aux colonnes de PresentMon, outil MIT, S29 : les colonnes sont lues par
le lot `presentation-L3`).

**Ce qui se mesure sur la machine de mesure, et ce qui ne s'y mesure pas.**

| Grandeur | macOS (Metal) | Ailleurs |
|----------|---------------|----------|
| heure de l'entrée | réception (winit) ; GameController si la fiche la donne | conçu sans être mesuré |
| heure d'affichage | heure de présentation du drawable, lue sur les images gardées, arrivée une image plus tard au moins (`gpu.md` P149) ; le marqueur de l'image se complète alors ; au repos, le marqueur de la dernière image reste incomplet jusqu'à l'image suivante, et `present.latency.read` le dit en attente | statistiques de DXGI, `present_timing` : conçu sans être mesuré |
| temps GPU | début et fin du tampon de commandes (`gpu.md`) | conçu sans être mesuré |
| ce que rien ne mesure | la pile d'entrée du système avant l'heure de réception ; le balayage de l'écran après l'heure d'affichage rapportée ; la réponse des cristaux de l'écran | idem (DEC-157 : pas de capteur) |

**L'indicateur de mesure** (`present.latency.flash`, éteint par défaut) : à un clic marqué (réel
ou injecté), un petit carré de `present.latency.flash_size_px` pixels logiques, au coin
`present.latency.flash_corner`, d'un gris de `present.latency.flash_level_permille` du blanc,
s'écrit dans l'image de sortie par une copie d'un petit tampon (sans shader, `gpu.md` §3.10) ; il
sert au banc matériel le jour où il existe (B8, conçu, non lancé, DEC-157).

**Les neuf sources de saccade de la spec et leur compteur** (EX-9, spec §15.2) :

| Source | Ce qui la rend observable |
|--------|---------------------------|
| 1. phase du plafond contre la synchronisation | impossible sur écran fixe (pas entier, §3.12) ; `present.status` : m et les images dont l'intervalle affiché diffère de l'intervalle visé (`phase_slips`) |
| 2. images perdues quand la carte graphique dépasse | `missed_target` et son retard ; temps GPU par image |
| 3. blocage de la présentation ou de l'acquisition | durées dans les marqueurs ; `signal_missed`, `acquire_timeout`, `present_wait_overrun` |
| 4. file pleine, carte graphique qui limite | images en vol effectives, `FrameLoad` (`frame.md`) |
| 5. redimensionnement, changement d'écran | `recreations`, `display_changes`, images sautées pendant la recréation |
| 6. changement de résolution dynamique | P3 : son compteur ; ce design publie ce dont la boucle a besoin (§3.12) |
| 7. précision du sommeil | précision mesurée du fil de présentation (p99, p99,9) et celle du conducteur (`frame.md`) |
| 8. boîte aux lettres et pilote naïf | mode effectif et sa raison ; images remplacées sans être montrées |
| 9. mode changé en silence | impossible : `present.mode_changed` avec sa raison à chaque changement |

### 3.15 Une seule interface de « mode basse latence » (T-LAT-13, T-LAT-5, R3)

`LatencyAssist` (§4) a un chemin présent partout, **`engine`** : notre pilote de rythme (§3.12).
Les outils des fabricants s'y branchent par le module `vendor_latency`, **par le pilote
seulement** (DEC-156) :

| Chemin | Vulkan (Windows, Linux) | Direct3D 12 (Windows) | Ailleurs |
|--------|-------------------------|-----------------------|----------|
| `reflex` | `VK_NV_low_latency2` (étude, S13), par `gpu.md` F31 | bibliothèque livrée avec le pilote, chargée au lancement, après lecture de sa licence (DEC-156) | — |
| `anti_lag` | `VK_AMD_anti_lag` (S35), par F31 | bibliothèque du pilote, idem | — |
| `xell` | — | la bibliothèque est livrée **avec le jeu**, pas avec le pilote (S15) : hors de DEC-156, **pas en P2** (question 4 (a) du §13.4, DEC-251) : bloquée et dite ; la question se rouvre quand une machine Windows de mesure existe et que sa licence est lue | — |

Le contrat est celui que la spec dit bien fait (§13 : « a-t-on attendu ? ») : quand un outil fait
le sommeil de l'image, notre pilote ne dort pas en plus ; quand il ne le fait pas, le nôtre le fait.
**Le fil du sommeil** : `LatencyAssist::sleep_before_input` est appelé par le fil de présentation
de la sortie (`t3dd-present-<n>`), après le signal de l'écran et avant qu'il lève le drapeau de
départ, jamais par un worker de frame, que `gpu.md` refuse (`gpu.wait_in_frame`, F31, amendement 1
ligne 15) ; ce fil est un fil dédié qui a le droit d'attendre (§3.6).
**Les marqueurs sont posés toujours** (T-LAT-13), même chemin éteint : les mêmes points que
`PacingMarkers` de `frame.md`, plus l'échantillon d'entrée (demande à `frame.md`, §13.6) et la
présentation ; avec le module absent, ils ne vont qu'aux marqueurs du moteur (§3.14). Le chemin
pris, forcé ou bloqué se lit par `vendor_latency.status`.

### 3.16 Plusieurs fenêtres, l'éditeur, le processus du jeu

Chaque fenêtre est une sortie de `frame.md` (§3.16 point 5) avec sa surface, son fil de
présentation, son horloge et ses réglages de portée `output` : un rythme par fenêtre (T-EDI-6),
redessin à la demande dans l'éditeur, rien au repos. Une fenêtre détachée sur un autre écran prend
la cadence de cet écran. L'image du jeu lancé par « Jouer » vient d'un processus enfant par une
surface partagée (`gpu.md` §3.19, DEC-207) et se compose dans la fenêtre de l'éditeur comme
n'importe quelle image ; ses entrées passent par l'éditeur, qui les **injecte** dans le processus
enfant par le canal de l'éditeur (P8), donc par le même chemin qu'une entrée réelle de l'enfant ;
le coût de ce passage se mesure par `prep-editeur-latence-entree` (T-EDI-6), non mesuré ici.

### 3.17 Le module `xr` (T-XR-1, T-XR-2, T-XR-5 à T-XR-7)

**Éteint par défaut, bloqué et visible sans casque** (DEC-142, DEC-182). Deux chemins, un module
(amendement 2, accordé à l'amendement 7 de `gpu.md` et à ses retouches) : **OpenXR** (Windows,
Linux, Android) et **les services de composition d'Apple** (visionOS ; macOS 26 pour le rendu d'un
Mac vers un casque). Sur l'un et l'autre, les objets natifs de la carte vivent dans les
crates-frontière de `gpu.md` (DEC-251 ; par analogie sous Apple, `gpu.md` §3.20 point 7) : ce module
n'en reçoit que des types sûrs et de simples valeurs, et reste en Rust sûr. Le module non choisi, ni
OpenXR, ni les services de composition, ni la liaison de la carte ne sont compilés (§3.3).

**Ce qui est commun aux deux chemins.** Des surfaces faites des images du runtime
(`SurfaceTarget::Runtime`, `gpu.md` §4), en **vues au pluriel**. Le fil `t3dd-xr-frame`
(`spawn_dedicated`, `Peripheral { clock: true }`, §3.6) est **le fil de présentation de la sortie
du casque** : il crée la session et tout ce qu'elle rend, et rien n'en sort ; les marques `Send` de
l'attente et du flot ne sont pas vérifiées (`gpu.md` §13.3), et ce choix n'en demande aucune (PX7).
Sa boucle est pilotée par le runtime : attendre le signal d'image du runtime ; fournir à `frame.md`
une source d'horloge extérieure de genre `XrRuntime` (`frame.md` §3.16 point 3), avec l'heure
d'affichage prédite ; commencer l'image ; acquérir ; réveiller le conducteur ; recevoir « image
soumise » ; présenter ; finir l'image. La pose se relit au dernier instant avant la soumission
(même chemin `submit` que la caméra, §3.11). L'attente du runtime n'a pas de délai dans son API :
comme l'appel de présentation sous Wayland (§3.13), elle est **non bornée, comptée et dite**, sur ce
seul fil, sans arrêter un fil de l'image. La reprojection est celle du runtime ; la nôtre reste
**rotation seule** (T-XR-5). Le regard et les mains ne passent jamais par le journal ni par une
réplique sans accord explicite (T-XR-6 : un filtre de genre dans les enregistrements d'entrée, test
`gaze_and_hands_never_logged`). La latence publiée va de la pose prédite à la soumission, jamais
« du mouvement au photon » (T-XR-7).

**OpenXR.** **Décidé** (question 8 (a) du §13.4, DEC-251) et **écrit par `gpu.md`** (amendement 7,
§3.20 « la session d'un casque », F33) : la création de la session, sa liaison graphique et les
chaînes d'images du runtime vivent dans les crates-frontière de Vulkan et de Direct3D 12 de
`gpu.md`, avec leurs lignes d'audit ; `t3dd_openxr_bridge` ne garde que **le chargeur, l'instance
et l'attente d'image** (FX1, FX2, FX4) ; FX3 et FX5, PX2, PX3 et PX5 sont passées à `gpu.md` (§10).
Le déroulé, sur `t3dd-xr-frame` :

1. FX1 charge le chargeur ; FX2 crée l'instance d'OpenXR 1.1 avec l'extension de liaison de la
   carte : sous Vulkan, `XR_KHR_vulkan_enable` quand le runtime l'offre, sinon
   `XR_KHR_vulkan_enable2` (la première laisse la frontière Vulkan créer seule son instance et son
   appareil, sans appel non sûr de plus) ; sous Direct3D 12, `XR_KHR_D3D12_enable`. L'instance se
   prête (`&openxr::Instance`), avec l'identifiant du système.
2. `t3dd_xr` lit les exigences du runtime par des appels sûrs de la crate et les passe à
   `t3dd_gpu` en simples valeurs (`DeviceOptions::runtime`, `RuntimeConstraints` : noms
   d'extensions, bornes de version, adaptateur imposé) ; sous Vulkan, l'adaptateur que le runtime
   impose se lit par `t3dd_gpu_vulkan::xr_adapter`. Si l'appareil ouvert ne les tient pas,
   l'allumage du module `xr` **rouvre une fois** le module `gpu` (le chemin de la réouverture,
   `gpu.md` §3.21 ; une coupure de l'image comme une réouverture, dite par son événement).
3. `create_xr_session` **de la réalisation de l'appareil ouvert** (`t3dd_gpu_vulkan` ou
   `t3dd_gpu_d3d12`, sous leur option `xr` ; `t3dd_gpu` ne nomme aucun type d'OpenXR) rend
   `XrSessionParts` : `session`, l'enveloppe `XrSession` (commencer et finir la session, demander
   la sortie, jeux d'actions, espaces, vues situées ; aucune création de chaîne d'images) ;
   `waiter`, l'attente d'image telle quelle (`openxr::FrameWaiter`) ; `frames`, le flot d'images
   derrière le jeton de soumission de la file principale (`XrFrameGate::begin`,
   `end(display_time, views, blend)`, qui construit les couches de projection dans la frontière :
   ce design ne donne que la pose, le champ et le rectangle de chaque vue) ; `surface`, la surface
   du runtime.
4. L'attente d'image passe à FX4, qui ne reçoit plus le flot de la crate : **le début et la fin
   d'une image sont appelés par `t3dd_xr` sur `XrFrameGate`**, parce qu'une crate-frontière
   n'emploie aucune crate du moteur (§10, « Règles de la frontière ») ; les vues se situent par
   l'enveloppe ; les modes de mélange se lisent sur l'instance (FX4).

**Le verrou, carte par carte** (`gpu.md` §3.20, point 6) : tant que la liste des lignes d'audit
que la frontière **de la carte ouverte** engage et qui ne sont pas lues pour son API n'est pas vide
(Vulkan : P113, P196, P197, P199, et P202, P203 pour la seule voie `XR_KHR_vulkan_enable2` ;
Direct3D 12 : P113, P196, P197, P200, P201), `xr_adapter` et `create_xr_session` refusent par
`gpu.path_blocked { capability: "xr_session", reason }` avant de toucher à leurs arguments, et
`xr.session.create` rend ce refus tel quel (§9) ; une carte ne s'ouvre jamais par la lecture d'une
autre. **L'ordre de destruction** (PX6, tenu par la possession) : la surface du runtime d'abord (ses
images sortent de la table à leur époque, puis ses chaînes sont détruites) ; puis l'enveloppe, le
flot et l'attente, dans n'importe quel ordre : la dernière copie de la session détruit la session
native, et la session de la crate tient son instance (`SessionInner`, lu par `gpu.md`) ; l'instance
tient son chargeur et ne le lâche qu'après l'instance native (X2). Aucun ordre n'est donc à tenir à
la main entre `t3dd_openxr_bridge` et `gpu.md`.

**La reprise après `gpu.queue_busy`** (retouches de l'amendement 7 de `gpu.md`, §3.20 point 4).
`XrFrameGate::begin` et `end`, et `acquire` et `present` d'une surface de runtime, prennent le jeton
de soumission de la file principale comme une soumission ; tenu, l'appel est refusé par
`gpu.queue_busy` sans rien faire. Le jeton n'est tenu que le temps de l'appel natif d'une
soumission, sans aucune attente dedans (`gpu.md`, invariant 6). `t3dd-xr-frame` **cède son tour**
(`std::thread::yield_now`, sans sommeil ni verrou) et refait l'appel, jusqu'à une **borne** :
l'échéance que le runtime a donnée pour l'image, moins une marge de
`xr.busy_retry_margin_permille` millièmes de la période d'affichage du runtime (sous OpenXR :
l'heure d'affichage prédite et la période prédite, rendues par l'attente ; sous visionOS : l'échéance
de rendu de l'image et l'écart entre ses deux dernières heures de présentation prédites, rendus par
la boucle de la couche, si `gpu.md` y fait refuser un appel par `gpu.queue_busy`). La borne passée,
l'image du casque est **perdue et comptée** (`LostReason::RuntimeQueueBusy`, §4) ; ce que le runtime
fait d'une image commencée et non finie est la règle de la boucle, non relue (PX4). Comptes, dans
`xr.status` : `busy_retries` (appels refaits), `busy_lost` (images perdues à la borne), la plus longue
suite de reprises d'une image. **Coût** : rien sur le chemin d'une soumission, rien pour un jeu sans
casque ; une reprise coûte un `yield_now` et l'échange atomique du jeton ; aucun cœur n'est pris
au-delà de la borne. Le défaut de la marge attend une mesure sur un casque (TM-P5, §13.2).

**Le casque d'Apple** (visionOS ; macOS 26 pour le rendu d'un Mac vers un casque ; T-XR-2,
DEC-184). visionOS n'a pas d'OpenXR : un espace immersif s'y dessine par les services de composition
d'Apple. Leurs textures et la boucle d'une image sont **dans la frontière Metal de `gpu.md`** (F34 :
`compositor_adapter`, `create_compositor_session`, `CompositorFrameGate`, la surface de la couche ;
lot `metal-pont-xr`, `gpu.md` §3.20 point 7), pas dans une crate-frontière de ce design. Ce que ce
design en écrit :

1. **La scène et la couche.** La couche n'est donnée à une application que par une scène SwiftUI,
   contenu d'un espace immersif (C1) ; UIKit a un rôle de scène pour un espace immersif, sans moyen
   écrit d'en tirer la couche (C2), et l'essai rapporté échoue (C3). **Comment une application
   écrite en Rust reçoit la couche n'est pas établi** : ce design n'invente pas la voie. Ce qu'il
   fixe, quelle qu'elle soit : la couche reçue passe tout droit à la frontière Metal, qui l'enveloppe
   et la tient (`CompositorRenderer`, P204 de `gpu.md`) ; aucune crate de ce design ne tient son
   pointeur ni ne le passe comme une simple valeur (la voie (a) que DEC-251 a écartée pour la
   carte) ; `t3dd_xr` demande la couche reçue à `t3dd_gpu_metal` par un appel sûr qui la rend
   enveloppée, ou rien (demande à `gpu.md`, §13.6). D'ici là, ce chemin est **bloqué par son nom** :
   sous visionOS, `xr.session.create` rend `xr.blocked { reason: "compositor_layer_not_received" }`.
   Écart au §13.1.
2. **Le fil de la boucle.** `CompositorFrameGate` n'est ni `Send` ni `Sync` (`gpu.md` P205) :
   `compositor_adapter` puis l'ouverture de l'appareil sous l'adaptateur imposé
   (`RuntimeConstraints`), puis `create_compositor_session`, se font sur `t3dd-xr-frame`, où vivent
   ensuite la boucle et la surface de la couche, un appel à la fois, comme pour OpenXR. La boucle,
   dans l'ordre que tient `CompositorFrameGate` : prendre l'image suivante ; prévoir ses heures ;
   attendre l'heure optimale de lecture de l'entrée (l'attente de ce fil, `park_timeout` jusqu'à
   l'heure lue ; la base de temps des heures de la couche contre l'horloge monotone du moteur n'est
   pas lue, lot `xr-L2`) ; lire la pose et les vues ; mettre l'image à jour ; commencer la
   soumission ; acquérir (les textures inscrites dans la table) ; réveiller le conducteur ; recevoir
   « image soumise » ; présenter (encodé par la frontière) ; finir la soumission. **L'état de la
   couche** (en pause, en marche, invalidée, C2) : en pause, le fil attend qu'elle reparte, et
   `xr.status` le dit ; invalidée, la session finit comme à `xr.session.destroy`.
3. **Les heures et les vues, de simples valeurs.** L'heure de présentation prédite fait la source
   d'horloge `XrRuntime` de `frame.md`, comme l'heure d'affichage prédite d'OpenXR ; l'échéance de
   rendu borne la reprise ; les vues (transformation, tangentes, rectangle de chaque vue) arrivent
   en nombres, et la caméra s'en sert par le chemin `submit` (§3.11). **La pose de l'appareil** :
   Apple la veut posée sur l'image comme un objet d'ARKit, prédit pour l'heure de présentation (C2) ;
   cet objet ne quitte pas la frontière Metal, qui le prend d'ARKit et le pose sur l'image, et ce
   design n'en reçoit que la pose en nombres (demande à `gpu.md`, §13.6). Les mains et le regard
   sous visionOS ne sont pas écrits par cet amendement (ARKit, avec l'accord de la personne ; non
   lus) : T-XR-6 s'y appliquera tel quel.
4. **Le lot** : `xr-L2` (§14), après `xr-L1` et `metal-pont-xr`.

**Le regard** (T-XR-4) arrive comme un genre d'enregistrement d'entrée, filtré du journal
(T-XR-6) ; la fovéation qu'il piloterait est à P3, et la fovéation pilotée par le regard n'est pas
écrite avant le conseil sur les brevets (T-NON-21). **Le mélange avec les caméras du casque**
(T-XR-9, NICE) : le mode de mélange de l'environnement que le runtime annonce (opaque, additif, par
transparence) se lit et se choisit par `xr.blend_mode` ; bloqué sans casque, comme le reste.

### 3.18 Réglages système d'accessibilité, zones sûres, curseur (T-UI-7, T-UI-9)

Le module `window` est **l'auteur des faits d'accessibilité de la plateforme que `reglages.md`
définit déjà** (§3.4, table par plateforme §3.19) : `platform.a11y.text_scale`,
`platform.a11y.high_contrast`, `platform.a11y.reduce_motion`, `platform.a11y.captions`, dont les
réglages `ui_access.*` de P3b tirent leurs valeurs de départ. Il n'en crée pas d'autre famille ;
il demande **un seul fait de plus** dans cette famille, `platform.a11y.screen_reader` (un lecteur
d'écran est actif), à `reglages.md` (§13.6). Chacun est **absent avec sa raison** là où il n'est
pas lu (table des chemins, ligne `[accessibility]`) ; il se relit **sur l'avis du système** là où
il en donne un (Windows : `WM_SETTINGCHANGE` de la fenêtre cachée de la frontière ; macOS : la
notification des options d'affichage de l'accessibilité, par la frontière d'Apple), sinon au
retour du focus, jamais sur un minuteur. La zone sûre d'une fenêtre (encoche, coins arrondis,
bords d'un téléviseur) se lit par `window.get`, par le chemin natif de la ligne `[safe_area]`
(lot `fenetre-L2`) ; d'ici là, absente avec sa raison. Le curseur est celui du système (aucun
curseur dessiné par le moteur, donc aucune image de retard sur le curseur) : visible, caché,
confiné, verrouillé, et sa forme, par `window.set`.

### 3.19 Sans fenêtre

Un hôte sans fenêtre (`window` absent ou éteint) garde le conducteur sur le fil principal ; le
module `input` sert l'injection et le rejeu, et les manettes **seulement si leur chemin est nommé**
(`input.gamepad.path` à `native`, `xinput` ou `gilrs`) : sans fenêtre, `auto` vaut `off`, rien n'est
chargé (ni GameInput, ni gilrs, ni fil des entrées brutes), ce qui est le cas d'un serveur dédié ;
un outil sans fenêtre qui veut les manettes nomme leur chemin, et sous Windows le fil
`t3dd-input-raw` est alors lancé pour elles seules (§3.6 ; amendement 12, point 17) ; le module `present` sert les surfaces hors
écran de `gpu.md` à `frame.output.rate_hz`, par le minuteur de son fil de présentation (aucun
signal d'écran). **Ce minuteur est le signal de cet étage** : il suit le même protocole du repos
que la fenêtre (§3.12 : `running`, `dated`, `paused`), le fil de présentation réveille le conducteur
à chaque image due, et `PresentStage::next_due` y vaut `None` comme ailleurs ; **cet étage n'est donc
pas un étage « à cadence propre qui suit `next_due` »** au sens de `frame.md` amendement 22 point 10
(a) (3), qui ne vaut que pour un étage sans fil de présentation, comme l'étage d'essai de P1 ; une
demande datée au repos y est servie par le minuteur en `dated`, à son heure (amendement 12, point 23).
Les marqueurs s'y écrivent de même (heure d'affichage : celle de la fin GPU,
dite estimée). C'est ainsi que `examples/p2-fenetre` se lance sans fenêtre (§12).

### 3.20 L'interface qu'une console remplit (DEC-148 point 4)

winit est **une** réalisation, pas le contrat. La boucle, les fenêtres, les écrans et les
producteurs d'entrées passent par quatre traits objets, appelés à des frontières froides (D14 :
aucun générique public entre crates), comme `gpu.md` §3.23 le fait pour la carte graphique :

| Trait | Appelé | Ce qu'il fait | Réalisé par |
|-------|--------|---------------|-------------|
| `WindowBackend` | une fois, au démarrage, sur le fil principal ; puis par la boucle qu'il fait tourner | faire tourner la boucle du système jusqu'à l'arrêt ; créer, régler, détruire une fenêtre native à la demande ; donner ses poignées (`raw-window-handle`) ; réveiller la boucle | winit (toutes les plateformes de bureau et mobiles) ; le kit d'une console, dans le dépôt du constructeur |
| `DisplaySource` | à chaque relecture (§3.8) | écrire la liste des écrans dans un tableau réservé ; dire s'il donne un avis de changement | winit, complété par la frontière de Windows et `NSScreen` ; le kit |
| `InputProducer` | une fois, à l'allumage d'`input`, puis sur son fil | écrire des enregistrements de 64 octets dans **son** anneau et avancer la case de ses appareils (§3.9), jusqu'à son jeton d'arrêt | winit (dans `WindowBackend`), gilrs, les entrées brutes avec GameInput (et XInput en repli) sous Windows, GameController ; le kit (GameInput sous Xbox, l'interface d'entrée du kit ailleurs) |
| `TimingSource` | sur le fil de présentation (§4) | le signal de l'écran, borné ; la pause | chaque chemin de la ligne `[clock]` ; le kit |

Tout le reste (la table des fenêtres et son cycle de vie, les anneaux, la frontière, la carte
d'entrées, le rythme, les marqueurs, les commandes, les réglages) est **commun** et n'est jamais
réécrit par une réalisation. Un dépôt de console fournit ses quatre réalisations, sous sa
licence, et se branche sans changer le moteur. Pour le prouver juste, `t3dd_platform::conformance`
et `t3dd_input::conformance` sont des jeux d'essais que toute réalisation joue (derrière une
option que seuls les essais activent, absente d'un jeu livré, DEC-101) : une boucle d'essai qui
crée, règle et détruit des fenêtres dans l'ordre des surfaces, des écrans qui changent, un
producteur qui remplit et déborde son anneau. winit et la source de rythme d'essai les jouent en
CI.

## 4. API publique

Esquisses de signatures, en anglais comme le code. Aucun générique public entre crates : les
seuls traits sont des traits objets appelés à des frontières froides (création d'un producteur,
d'une source de rythme, d'un outil de fabricant) ou une fois par pas et par image (le point
d'accroche de la frontière, l'étage de sortie), comme `frame.md` les définit.

```rust
// --- t3dd_platform (module `window`) ---
define_handle! { pub struct WindowId; }                       // generational, from core.md
pub struct DisplayKey(pub u64);   // native display identity; asked of core.md as a shared type (§13.6)
pub struct DisplayInfo {
    pub key: DisplayKey, pub name: NameId, pub position_px: [i32; 2], pub size_px: [u32; 2], pub scale: f64,
    pub nominal: Rate,                                         // exact where the platform gives a fraction
    pub variable_range: Option<(NanoDuration, NanoDuration)>,  // min and max refresh interval, when read
    pub hdr: HdrCaps, pub adapter: Option<AdapterId>,          // AdapterId from gpu.md
}
pub struct HdrCaps { pub current_headroom: Option<f32>, pub potential_headroom: Option<f32>, pub peak_nits: Option<f32>, pub profiles: OutputProfileSet }
pub enum WindowMode { Windowed, Borderless { display: Option<DisplayKey> }, Exclusive { display: DisplayKey, mode: VideoModeId } }
pub enum CursorMode { Visible, Hidden, Confined, Locked }
pub struct WindowSpec { pub title: NameId, pub size_px: Option<[u32; 2]>, pub mode: WindowMode, pub decorations: bool, pub ime: bool }
pub enum WindowChange { Title(NameId), Size([u32; 2]), Position([i32; 2]), Mode(WindowMode), Cursor(CursorMode), CursorIcon(CursorIconId), Ime(bool), Decorations(bool),
                        Visible(bool), Minimized(bool), Maximized(bool), Focus, Attention(AttentionKind) }   // the system may refuse; window.get says what it did
pub enum WindowNotice {                                        // fixed size; one ring per reader (present thread, frame output, commands)
    Created { id: WindowId }, Resized { id: WindowId, size_px: [u32; 2], scale: f64 }, Moved { id: WindowId },
    Focus { id: WindowId, focused: bool }, Occluded { id: WindowId, occluded: bool }, DisplayChanged { id: WindowId, display: DisplayKey },
    SurfaceRevoked { id: WindowId }, SurfaceRestored { id: WindowId }, CloseRequested { id: WindowId }, Destroyed { id: WindowId },
}
/// Shared hold of the native window (infrastructure, off-frame, one per window, listed by window.list).
/// Implements gpu.md's SurfaceWindow; the last hold is always dropped on the main thread (§3.7).
pub struct WindowKeepAlive { /* winit window, shared */ }
pub struct WindowClient;                                       // Send + Sync; never calls the window system itself
impl WindowClient {
    pub fn request_create(&self, spec: &WindowSpec) -> Result<WindowId, WindowError>;   // window.table_full, window.no_display
    pub fn request_change(&self, id: WindowId, change: &WindowChange) -> Result<(), WindowError>;  // window.stale_handle
    pub fn request_destroy(&self, id: WindowId) -> Result<(), WindowError>;
    pub fn displays(&self) -> DisplayListView<'_>;             // sequenced read, no lock
    pub fn window(&self, id: WindowId) -> Result<WindowView, WindowError>;
}
/// Given the main thread by the facade when the `window` module is present (asked of core.md, §13.6).
pub struct WindowPump;
impl WindowPump {
    pub fn new(attached: AttachedThread, backend: Box<dyn WindowBackend>, producers: PumpProducers, settings: &WindowSettings) -> Result<WindowPump, WindowError>;
    pub fn run(self) -> Result<PumpReport, WindowError>;       // returns when the engine stops; never returns on iOS and the Web (§3.7)
}
/// The contract a realisation fills (winit here, a console kit elsewhere, §3.20); cold calls only.
pub trait WindowBackend {
    fn run(self: Box<Self>, host: &mut dyn PumpHost) -> Result<PumpReport, WindowError>;  // owns the main thread until stop
}
pub trait PumpHost {                                           // what the shared code gives the realisation, on the main thread
    fn on_event(&mut self, event: &PlatformEvent, received: Nanos);      // dated at receipt, written to its ring
    fn take_requests(&mut self, out: &mut dyn NativeWindows);           // create, change, destroy, lend-back of a surface (Apple)
}
pub trait NativeWindows { fn create(&mut self, spec: &WindowSpec) -> Result<NativeWindowId, WindowError>; fn change(&mut self, id: NativeWindowId, change: &WindowChange) -> Result<(), WindowError>; fn destroy(&mut self, id: NativeWindowId); }
pub trait DisplaySource { fn read(&mut self, out: &mut DisplayTable) -> DisplayReadOutcome; fn notifies_changes(&self) -> bool; }

// --- t3dd_input (module `input`) ---
define_handle! { pub struct InputDeviceId; }
#[repr(C, align(64))]
pub struct InputRecord { pub at_ns: u64, pub seq: u32, pub device: u32, pub window: u32, pub kind: InputKind, pub flags: RecordFlags,
                         pub code: u16, pub payload: [u8; 36], _reserved: u32 }             // 64 bytes: a format
pub enum InputKind { Key, Button, Axis, Relative, Wheel, Touch, Text, Attach, Detach }   // repr(u8)
pub struct ProducerRing { /* SpscRing<InputRecord> of core.md + text bytes; exactly one writer */ }
pub struct InputStateBoard { /* per device slot: monotonic sums (AtomicI64, MOTION_SUM_SCALE), sequenced axis values (one writer) or packed injected values, held-button bit words */ }
// The four value kinds an input command takes (a command declared `play = input` by a game module; no other catalogue)
pub enum InputValueKind { Press, Scalar, Planar, Motion }
pub struct InputPress { pub down: bool }  pub struct InputScalar { pub value: f32 }
pub struct InputPlanar { pub x: f32, pub y: f32 }  pub struct InputMotion { pub dx: f32, pub dy: f32 }
pub enum Element { Key(PhysicalKey), Face(FacePosition), Trigger(Side), Stick(Side), Pad(PadControl), MouseAxis(Axis2), MouseButton(u8), Wheel(Axis2), Touch(u8) }   // named by position
pub enum Gesture { Down, Up, Held { ms: Option<u32> }, Tap { ms: Option<u32> }, Double { gap_ms: Option<u32> }, Toggle }   // None: the player's input.gesture.*
pub enum Slot { Whole, X, Y, PlusX, MinusX, PlusY, MinusY }
pub struct SituationMask(pub u64);                             // SITUATION_BITS = 64: one word, one mask test
pub struct MapRow { pub element: Element, pub gesture: Gesture, pub when: SituationMask, pub together: bool, pub command: CommandId, pub slot: Slot }
pub struct SourceShape { pub dead_inner: f32, pub dead_outer: f32, pub radial: bool, pub sensitivity: f32, pub curve_exponent: f32, pub invert: [bool; 2], pub smoothing_ms: Option<u32> }
pub struct InputMap { /* rows ranged by element code, tables reserved at load; one per player once his rows are applied */ }
impl InputMap {
    pub fn load(bytes: &[u8], commands: &InputCommandCatalog, limits: &MapLimits) -> Result<InputMap, MapError>;   // off-frame; unknown_command, kind_mismatch, ambiguous_rows, duplicate_row
    pub fn with_player(&self, rows: &[MapRow], shapes: &[(Element, SourceShape)]) -> Result<InputMap, MapError>; // background job, swapped at a service point
}
pub struct Situations;                                         // per player, one AtomicU64 read at each boundary
impl Situations { pub fn set(&self, player: PlayerId, on: SituationMask, off: SituationMask); }
/// The consumer side of every ring; implements the boundary hook asked of frame.md (§13.6).
pub struct InputSampler;
impl BoundarySampler for InputSampler {
    fn sample(&mut self, at: BoundaryAt, sink: &mut dyn PlayActionSink) -> SampleReport;   // never allocates, never waits
}
/// Read-only glance at the start of an image and before submission; fills a buffer the image lot owns.
pub struct InputGlance;
impl InputGlance { pub fn read(&self, shown_step: TickIndex, out: &mut LateInputBuffer) -> InputSinceBoundary<'_>; }   // bounded re-reads (input.read_retries)
pub(crate) struct InjectionPort;                               // internal to the crate (amendment 8, point 73): input.event.simulate writes here
impl InjectionPort { pub(crate) fn check(&self, event: &InjectedEvent<'_>) -> Result<CheckedInjection, InputError>; pub(crate) fn begin(&self, events: usize) -> InjectionCall<'_>; }  // two steps (amendment 8, point 78): check writes nothing; only a full queue stops write, said by the warning input.ring_full; CheckedInjection borrows nothing (point 96)
pub trait InputProducer: Send { fn run(&mut self, out: &mut ProducerRing, board: &InputStateBoard, stop: &StopToken); }   // gilrs, raw input, a console kit; on its own thread (§3.20)
/// XInput on Windows (rusty-xinput): made and used on t3dd-input-raw only, never shared; its one reader.
pub trait PadPoller { fn poll(&mut self, out: &mut ProducerRing, board: &InputStateBoard, now: Nanos) -> PollReport; }   // never waits on anything but the system call
pub struct ReadAims { /* last boundary instant and step period (written by the sampler), next departure per output (written by each present thread): atomic words */ }
impl ReadAims { pub fn next_read(&self, now: Nanos, lead: NanoDuration) -> Option<Nanos>; }   // None: no pad, or at rest (rest cadence)
// --- t3dd_input: the gamepads under Windows (amendment 12, DEC-268); InputPath gains GameInput ---
pub enum PadPath { GameInput, Fallback, Gilrs, GameController, Off }   // which path serves the gamepads, said by input.gamepad.status
pub enum PadPathReason { Native, Forced, NoRuntime, ApiRefused, WrongMachine, LoadFailed { code: i32 }, FallbackBlocked, NoWindowAutoOff, PathNotOnThisSystem }   // the last two: amendment 12, point 17
pub enum PadWake { Handle, Aimed { handle_stuck: bool } }   // how t3dd-input-raw is woken for GameInput (amendment 12, point 11); said by input.gamepad.status
/// Writes the readings the GameInput boundary hands over (t3dd_win32_bridge::PadSink) into the ring of t3dd-input-raw;
/// fixed tables reserved at switch-on, one slot per device; never allocates, never waits.
pub(crate) struct GameInputPads { /* per slot: last state, last recorded axis values, generation; the clock pair of the last wake */ }
/// The wake floor of the gamepad axes (input.gamepad.axis_change_floor_permille), called by every gamepad producer on every platform
/// (amendment 12, point 26): true when the reading becomes a ring record (|read - last_recorded| >= floor, or read is a bound of the course,
/// or read is the neutral value); the device's slot in InputStateBoard always takes the exact reading, whatever this returns.
pub(crate) fn axis_moved(last_recorded: f32, read: f32, floor: f32, course: AxisCourse) -> bool;   // AxisCourse: Trigger (0..1) or Stick (-1..1)

// --- asked of frame.md (§13.6): the hook and the type it hands to the late presentation, in t3dd_frame ---
// --- coded in P2 by frame-accroche-entrees; LatePresentation, which takes InputSinceBoundary, then by frame-presentation-tardive ---
pub trait BoundarySampler: Send { fn sample(&mut self, at: BoundaryAt, sink: &mut dyn PlayActionSink) -> SampleReport; }
pub struct BoundaryAt { pub track: TrackId, pub tick: TickIndex, pub now: Nanos }
pub struct LateInputValue { pub player: PlayerId, pub command: CommandId, pub value: [f32; 2] }   // CommandId of commandes.md: no other identity
pub struct InputSinceBoundary<'a> { pub boundary_tick: TickIndex, pub newest_at: Nanos, pub newest_from_os: bool, pub values: &'a [LateInputValue] }
// --- asked of commandes.md (§13.6), in t3dd_command ---
pub trait PlayActionSink { fn push(&mut self, command: CommandId, source: SourceId, args: &dyn PlayArgs) -> Result<(), PlayRefusal>; }

// --- t3dd_present (module `present`) ---
pub enum PresentMode { Auto, FifoPaced, Mailbox, Fifo, Immediate }
pub enum ClockPath { DisplayLink, Waitable, CompositorClock, PresentWait, PresentTiming, Choreographer, XrRuntime, Timer }
pub struct DisplaySignal { pub target_display: Nanos, pub render_deadline: Option<Nanos>, pub period: NanoDuration, pub path: ClockPath }
pub trait TimingSource: Send {                                 // one per output, on its present thread
    fn wait_signal(&mut self, surface: Option<&mut GpuSurface>, timeout: NanoDuration) -> SignalOutcome;   // Signal(DisplaySignal) | Woken | TimedOut | Occluded
    // surface: None while lent to the main thread. DisplayLink (Metal): link_update(), then park_timeout, then link_update() again (§3.6)
    fn set_paused(&mut self, paused: bool);
    fn path(&self) -> ClockPath;
}
pub struct PacingClock;                                        // implements frame.md's PresentationClock
pub struct PresentStage;                                       // implements frame.md's OutputStage
impl OutputStage for PresentStage {                             // frame.md §4 with its amendments 8 and 9 (as coded in t3dd_frame)
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest>;  // Some at every refresh the start flag and the in-flight bound allow while the signal runs; redraw when a request is held, or at the refresh due for a dated one; what is new is judged by the conductor (frame.md amendment 22 points 2 and 10; amendments 10 and 11)
    fn next_due(&self) -> Option<Nanos>;                          // None: the present thread wakes the conductor itself (WakeHandle)
    fn rate(&self) -> Option<Rate>;                               // None for a window (its cadence is the PresentationClock's); frame.output.rate_hz for an offscreen output
    fn graph(&self) -> GraphSlot;                                 // the image's graph; before render-graph.md, the minimal one of presentation-L1 (copy, SubmitTask, the notice node), posed by PresentStage itself
    fn image_done(&mut self, report: &ImageReport, copies: &PublishedCopies);   // hands the image's times to the present thread's prediction; rereads redraw
    fn system_image_requested(&mut self);                         // frame.md amendment 13 point 91: sets a plain bool, read by the next image_due
    fn system_image_requested_at(&mut self, display_at: Nanos);   // frame.md amendment 22 point 10 (c): keeps the nearest time, in its state and in the state word; served at the first refresh with V >= display_at - period / 2 (amendment 11)
    fn rest(&mut self, resting: bool);                            // frame.md amendment 22 point 10 (a): writes the state word (resting, nearest dated time), then unparks the present thread (amendment 11)
}
pub struct OutputStateWord { /* one per output, atomic: resting or not, the nearest dated time; written by PresentStage only, read by the present thread after each return and by the main thread when it applies the link's pause */ }   // amendment 11
pub struct ImageSubmitted { pub image: FrameIndex, pub output: TextureId, pub compose: Option<CommandTape>, pub submit_value: TimelinePoint }
pub struct PresentThread;                                      // owns the GpuSurface (lent to the main thread under Apple), the TimingSource, the markers ring
impl PresentThread { pub fn spawn(scheduler: &Scheduler, surface: Option<GpuSurface>, source: Box<dyn TimingSource>, requests: Option<ImageRequestHandle>, settings: &PresentSettings) -> Result<PresentHandle, PresentError>; }
// surface: None for a window, whose surface the present thread asks for after it starts (Apple: made on the main thread, §3.6)
pub struct SurfaceLoan { /* one slot per window: the surface moves to the main thread and back; a state word changed only by atomic exchange: home, lent, returned, to_destroy, orphan, none (§3.7); Send */ }
pub struct PresentHandle;                                      // Send + Sync: push ImageSubmitted, requests, read status
impl PresentHandle { pub fn image_submitted(&self, notice: ImageSubmitted) -> Result<(), PresentError>; pub fn status(&self) -> PresentStatusView<'_>; }   // never full by construction (§3.12)
impl PresentHandle { pub fn link_sink(&self) -> DisplayLinkSink; }   // Metal: the present thread to unpark, given to display_link at creation (gpu.md amendment 4 line 1); written by presentation-L2
pub struct ImageMarkers { /* fixed record per image; one writer per field, each field stamped with its image; complete when presented or lost */ }
impl ImageMarkers { pub fn milestone(&self, name: MilestoneId, image: FrameIndex, at: Nanos) -> Result<(), MarkerRefusal>; }   // one atomic write; present.milestone_dropped beyond the per-image bound
pub enum ImageOutcome { Displayed { at: Nanos, estimated: bool, late_by: Option<NanoDuration> }, Lost(LostReason) }
pub enum LostReason { NoReserve, AcquireTimeout, Occluded, Recreating, RejectedByApi, ReplacedUnseen, NoticeRingFull,
    RuntimeQueueBusy }   // amendment 2: a headset image whose retries after gpu.queue_busy reached their bound (§3.17)
pub trait LatencyAssist: Send {                                // T-LAT-13; `engine` always exists
    fn kind(&self) -> AssistKind;                              // Engine | Reflex | AntiLag | Xell
    fn sleep_before_input(&mut self, image: FrameIndex) -> AssistSlept;   // "did you wait?": Slept | NotSlept
    fn mark(&mut self, image: FrameIndex, marker: PacingMarker);
    fn report(&self) -> Option<AssistReport>;
}
pub enum OutputProfile { Sdr, ExtendedLinear, Hdr10Pq, Hlg }
```

`Rate`, `Nanos`, `NanoDuration`, `NameId`, `define_handle!`, `PlayerId`, `TickIndex`, `FrameIndex`
viennent de `core.md` ; `AttachedThread`, `Scheduler`, `StopToken` d'`ordonnanceur.md` ;
`OutputStage`, `PresentationClock`, `PacingMarker`, `GraphSlot`, `ImageRequest`, `ImageReport` de `frame.md` (et `ImageRequestHandle`, `OutputId`, `FrameConductor::image_requests`, de son amendement 13, point 91) ; `PublishedCopies` de `reglages.md` ;
`CommandId`, `SourceId`, `PlayArgs` de `commandes.md` ; `GpuSurface`, `SurfaceImage`, `TextureId`,
`CommandTape`, `TimelinePoint`, `AdapterId`, `MainThreadToken` de `gpu.md` (et `DisplayLinkControl`,
`DisplayLinkSink`, `LinkUpdate`, de ses amendements 3 et 4). Ce que ce design
demande d'ajouter à `frame.md` et `commandes.md` (le point d'accroche, `InputSinceBoundary`,
`LateInputValue`, le puits typé des actions) est écrit ici pour qu'on le relise, et demandé au
§13.6 : `t3dd_frame` est en couche 1 et ne peut pas nommer un type de `t3dd_input`. Une valeur
tardive est nommée par le `CommandId` de sa commande d'entrée, l'identité que `commandes.md`
donne déjà : aucun identifiant de plus, et aucun type défini deux fois.

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| boucle des événements, création et réglage des fenêtres, lecture des écrans, rappels de GameController et délégué du lien d'affichage (Apple : code de la frontière Metal, `force_push` puis `unpark` du fil de présentation), appels de la couche sur la surface prêtée (Apple : création et pose du lien, taille, destruction), réglages du lien par son `DisplayLinkControl` sans prêt (Apple : `set_paused`, `set_latency`, `set_rate_range`, appliqués par `source/display_link.rs`, appelé par `handoff.rs`) | `t3dd-window` (fil principal, `Main`) | à chaque événement du système ; à chaque lot de demandes ; sur avis des écrans ; à chaque mise à jour du lien tant qu'il n'est pas en pause ; jamais sur un minuteur au repos | anneaux à un écrivain ; file des demandes ; réveil de winit ; case de prêt de la surface ; puits du lien et `unpark` |
| datation et écriture d'un événement d'entrée | le producteur (fil principal, `t3dd-input-pad`, `t3dd-input-raw`, file principale d'Apple) | à l'arrivée | un enregistrement dans son anneau ; mots atomiques de la case de l'appareil |
| échantillonnage de la frontière, carte d'entrées, actions du pas | le worker du nœud 1 de la piste des entrées (`frame.md`) | au début de chaque pas | consommateur unique des anneaux ; écrit les actions du pas dans le monde de la piste (exclusif) |
| lecture du début de l'image, lecture avant la soumission | un worker de frame, nœuds exclusifs du lot d'image | à chaque image | lecture des mots atomiques, sans consommer |
| présentation tardive, verrou avant la soumission | idem (`LatePresentation` de `frame.md`, écrit en P2 par `frame-presentation-tardive`, point 95 (f)) | à chaque image | écriture du bloc de la caméra dans l'anneau d'envoi de l'image |
| attente du signal de l'écran, départ calculé, réveil du conducteur | `t3dd-present-<n>` | une fois par image visée | drapeau atomique « l'image peut partir » ; `WakeHandle` ; sous Apple, `link_update` (un `pop` du puits) avant et après chaque `park_timeout` (§3.6) |
| acquisition, présentation, heures d'affichage, marqueurs | `t3dd-present-<n>` | après chaque « image soumise » | anneau d'avis à un écrivain (le nœud après `SubmitTask`) ; jeton de soumission de `gpu.md` pour la petite soumission de la présentation |
| recréation de la surface | Apple : `resize_layer` par `t3dd-window` (surface prêtée), puis `recreate` par `t3dd-present-<n>` ; ailleurs : `t3dd-present-<n>` | hors de l'image, entre deux présentations | file des demandes ; case de prêt |
| décision du nombre d'images en vol, prévision du travail, mesure de la précision de l'attente | `t3dd-present-<n>` | à chaque image affichée ; calibration au démarrage, hors de l'image | histogrammes fixes du fil |
| manettes par GameInput (Windows ; amendement 12) | `t3dd-input-raw`, seul lecteur ; les rappels de GameInput exécutés sur lui par son répartiteur | au signal de la poignée du répartiteur, seulement quand une lecture au-dessus du seuil ou un avis d'appareil arrive, et de nouveau sans attendre tant que `Dispatch` dit qu'il reste du travail ; avec un seuil de réveil posé (pas par défaut), aussi juste avant chaque frontière et chaque départ, tant que le jeu tourne ; poignée déclarée bloquée : seulement à ces visées, et toutes les `input.pad.rest_poll_ms` au repos (§3.9) | son anneau ; mots atomiques des cases |
| manettes par gilrs | `t3dd-input-pad` (seulement quand gilrs sert : Linux ; le repli de Windows) | à l'événement de gilrs, ou à son délai | son anneau |
| manettes XInput (Windows, en repli seulement) | `t3dd-input-raw`, seul lecteur | juste avant chaque frontière de pas et chaque départ d'image (`ReadAims`) ; au repos, toutes les `input.pad.rest_poll_ms` ; tant qu'une manette XInput est branchée | son anneau ; les instants visés, mots atomiques |
| sommeil de l'outil du fabricant | `t3dd-present-<n>` | avant le départ de l'image, quand l'outil sert | — |
| chorégraphe | `t3dd-android-vsync` | à chaque rappel | case du signal, réveil du fil de présentation |
| boucle du runtime de casque | `t3dd-xr-frame` | à chaque signal du runtime | source d'horloge extérieure de `frame.md` ; et la présentation de la sortie du casque : début, acquisition, présentation, fin de l'image, et leurs reprises bornées après `gpu.queue_busy` (§3.17, amendement 2) |
| commandes `window.*`, `input.*`, `present.*` | le fil qui sert la commande ; écritures par anneau ; lectures par vues séquencées | hors de l'image | aucun verrou |
| rechargement de la carte d'entrées, carte effective d'un joueur après `input.row.*` ou `input.shape.set` | travail de fond (`Deferred`) puis échange au point de service | hors de l'image | échange de la carte au nœud S3 ; l'ancienne rendue quand ni frontière ni image en vol ne tient son époque (§3.10) |

**Place dans le recouvrement des étages (D3).** La simulation N + 1, la préparation de l'image N
et la carte graphique sur l'image N − 1 se recouvrent comme `frame.md` et `gpu.md` le disent ; ce
design n'ajoute **aucune** attente entre eux. La seule borne qu'il pose est celle des images en vol,
tenue par les compteurs (`completed`, `arm_wake`), jamais par une attente sur un fil de l'image.

**Points de synchronisation, et pourquoi chacun existe.** Le fil principal applique les demandes de
fenêtre parce que le système de fenêtres l'exige (W3, W4) ; la frontière est le seul consommateur
des anneaux parce qu'une entrée ne doit agir qu'une fois sur la simulation ; un seul fil à la fois
touche la surface parce qu'elle n'est pas `Sync` (`gpu.md` §3.20), et sous Apple le fil principal
la reçoit en prêt parce que les appels de la couche l'exigent (P154) ; la poignée de main de la
fenêtre retirée existe parce que le système libère la fenêtre native après le retour (§3.7).

## 6. Mémoire

| Donnée | Allocateur | Durée de vie | Sur le chemin d'une image ? |
|--------|------------|--------------|-----------------------------|
| anneaux d'entrée | un `SpscRing` par producteur, `input.ring_records` enregistrements de 64 octets, réservé à l'allumage du module | le module | une écriture par événement, une lecture par événement à la frontière ; **aucune allocation** |
| anneau de texte | `input.text_ring_bytes` octets par producteur de texte | le module | une copie par texte reçu |
| cases des appareils (`InputStateBoard`) | tableau de `input.devices.max` cases, réservé | le module | mots atomiques |
| table des appareils | idem | le module | une lecture de génération par enregistrement |
| carte d'entrées | tables réservées au chargement : `input.map.max_rows` lignes du projet, `input.map.max_player_rows` lignes par joueur, une table par code d'élément ; un mot de situations par joueur | jusqu'au rechargement, rendue quand plus aucune époque ne la tient (§3.10) | une recherche en table par front, un test de masque par ligne de l'élément |
| gestes en attente | `input.map.max_pending_gestures` cases par joueur, réservées | le module | lues seulement quand elles sont occupées |
| tampon des valeurs tardives d'une image | réservé dans les réserves du lot d'image, `input.map.max_commands` × joueurs | l'image | aucune allocation |
| table des fenêtres | `window.max` cases, réservée au démarrage | le module | lue par le fil de présentation à ses changements |
| anneaux des demandes et des avis de fenêtre | `window.request_capacity`, `window.notice_capacity` | le module | hors de l'image |
| liste des écrans | tableau réservé de `window.display.max` entrées, publié par une vue séquencée | le module | lecture séquencée par le fil de présentation |
| anneau des avis « image soumise » | `gpu.images_in_flight_capacity` places par sortie, jamais pleines (la borne des images en vol compte les avis en attente, §3.12) | la sortie | une écriture par image |
| anneau des marqueurs | `present.markers.records` enregistrements par sortie, chaque champ marqué de son image | la sortie | une écriture atomique par champ, plus celle de son numéro |
| anneau des jalons du jeu, table de leurs noms | `present.markers.records` × `present.milestones.per_image` entrées ; `present.milestones.max` noms | la sortie ; les noms, le module | une écriture atomique par jalon |
| table des cases du chorégraphe (Android) | `present.choreographer.slots` cases, réservées à la création de la boucle, pour tout le processus | le processus | aucune allocation ; table pleine : aucun rappel neuf n'est posé, l'image part sur le minuteur de repli et se compte (`present.choreographer_slots_full`) |
| histogrammes de prévision et de précision | fixes (même forme que D dans `frame.md` §3.9) | la sortie | deux incréments par image |
| la table des manettes de GameInput (Windows ; amendement 12) | réservée par la frontière à l'allumage : `input.devices.max` cases (l'appareil tenu, sa dernière lecture tenue, la marque « à lire ») ; la table des états de `GameInputPads`, de même taille | le module | une marque par rappel, une lecture tenue et rendue par lecture parcourue ; **aucune allocation** de notre code |
| ce que winit, gilrs et le moteur d'exécution de GameInput allouent eux-mêmes | leurs allocateurs | leurs objets | **hors de nos fils de l'image** ; le texte d'une méthode de saisie est une chaîne allouée par winit (W5) ; ce que GameInput alloue par lecture n'est pas écrit (la documentation dit les appareils et les lectures « des singletons comptés », GI9) ; le test C-2 compte ce que winit et gilrs allouent par l'allocateur de Rust s'ils tombent dans sa fenêtre (§12) ; **GameInput a son propre tas, que cet allocateur ne voit pas** : la CI de Windows relève hors du processus la croissance de sa mémoire privée sur dix mille lectures et la publie à part, comme une croissance de mémoire, pas comme un compte d'allocations (§3.9) |

**Budget en régime établi : 0 allocation du tas de notre code** (C-2), sur le chemin de l'entrée
(datation, écriture, échantillonnage, carte, actions), de l'image (lecture, verrou, avis) et de la
présentation (boucle du fil, marqueurs) ; 0 verrou ; aucune entrée-sortie sur un fil de l'image.
Les seules allocations : à l'allumage, au chargement d'une carte, à la création d'une fenêtre ou
d'une surface, à l'arrivée d'une manette (son nom), et dans winit, gilrs et GameInput (dites ci-dessus).

**Ce que coûte chaque passage** (cibles proposées, **estimations, non mesurées** ; les bancs du
§12 les chiffrent sur la machine de mesure) :

| Passage | Cible proposée | Banc |
|---------|----------------|------|
| dater et écrire un événement | ≤ 100 ns sur le producteur | B6 `bench/entree-haute-frequence` |
| échantillonner à la frontière | ≤ 50 ns par enregistrement, plus une recherche par front ; aucun enregistrement : une lecture d'index par anneau, et une lecture du compte des injections acceptées (amendement 8 point 81) | `bench/latence`, partie « frontière » |
| lire le début de l'image | ≤ 2 µs pour une population de quelques appareils | idem |
| décider le départ d'une image (fil de présentation) | ≤ 2 µs, plus le réveil du conducteur (dont `frame.md` §3.5 a mesuré le coût du réveilleur sur la machine de mesure) | B1 `bench/pilote-de-rythme` |
| marqueurs d'une image | ≤ 20 écritures atomiques, plus leurs numéros d'image | `bench/latence` |
| le réveil du fil de présentation par le lien d'affichage (Apple, chaque mise à jour) | sur le fil principal, le corps du délégué de `gpu.md` (un `force_push`, et, place prise, la libération de l'image remplacée ; un échange atomique, un signal du sémaphore si le fil dort) ; sur le fil de présentation, un réveil et un `pop` par tour ; aucune allocation ; aucun code de ce design sur le fil principal ; pas de cible chiffrée (le retard du réveil est une mesure, pas une estimation) | B2 `bench/modes-de-presentation`, `bench/pacing` |
| attente active du départ | au plus `present.wait.spin_budget_permille` d'un cœur à la cadence courante | B5 `bench/precision-limiteur` |
| lire GameInput (Windows ; amendement 12), sur `t3dd-input-raw`, à chaque lecture neuve | un réveil par signal du répartiteur (plusieurs lectures peuvent arriver en un réveil), un `Dispatch`, et par lecture : un appel au système, une différence d'états, au plus un enregistrement par élément changé ; ≤ 1 µs par lecture proposé, **non mesuré** ; rien sans lecture neuve | B6 (Windows, dès qu'une machine existe) |
| lire XInput (Windows, en repli seulement), sur `t3dd-input-raw`, à chaque pas et à chaque image tant qu'une manette est branchée | un réveil et un appel au système par manette, sur un fil qui n'est pas un worker ; son coût n'est pas donné par la documentation (aucune page lue ne le chiffre), **non mesuré** ; rien sans manette XInput | B6 (Windows, dès qu'une machine existe) |
| un front par la carte d'entrées | une recherche en table et un test de masque par ligne de l'élément ; un pas sans événement : une comparaison par anneau | B10 `bench/carte-entrees` |

**Quand rien ne change** (D16, C-5) : aucune image due, donc aucune lecture, aucun verrou, aucun
avis, aucune présentation ; le lien d'affichage et le chorégraphe sont en pause ; les producteurs
dorment dans le système.

**Les réveils au repos, tous, et ce qu'ils coûtent** (C-5 ; DEC-241 a fixé pour la carte graphique
« sans redessin : aucun réveil » ; ce design s'y tient partout où le système donne un avis, et dit
chaque exception) :

| Réveil | Plateformes | Quand | Coût | Ce qui le retirerait |
|--------|-------------|-------|------|----------------------|
| relecture des écrans | toutes | **jamais au repos** : sur avis (Windows, macOS), aux événements de la fenêtre, au réveil après un repos (§3.8) | rien au repos | — |
| fil de présentation, lien d'affichage, chorégraphe | toutes | **jamais au repos** : l'étage mis au repos par le conducteur, signaux en pause, fil garé sans délai (§3.12, « Le repos de l'étage ») ; pendant une image datée attendue (une vidéo), le fil seul à chaque rafraîchissement, le conducteur seulement aux images dues | rien | — |
| fil des entrées brutes, gestionnaires de GameController, fil principal | Windows ; Apple ; toutes | seulement sur un événement du système | rien sans événement | — |
| manettes par GameInput, sur `t3dd-input-raw` (amendement 12) | Windows | **jamais de notre fait** : seulement à l'arrivée d'une lecture (au-dessus du seuil de réveil quand il est posé, pas par défaut) ou d'un avis d'appareil (la poignée du répartiteur, GI8) ; poignée déclarée bloquée (§3.9) : toutes les `input.pad.rest_poll_ms`, dit | rien sans lecture ; **qu'un appareil immobile produise des lectures n'est pas écrit** (GI7, GI9) ; s'il en produit : sous le plancher des axes, **un réveil du fil par lecture**, sans événement (la case prend la valeur, ni conducteur ni image) : **par défaut, ce réveil existe**, à la cadence des rapports de l'appareil, tant qu'une manette bruitée est branchée ; **au-dessus du plancher, un enregistrement, donc un réveil du conducteur et une image, à la cadence des rapports de l'appareil** : écart déclaré (§13.1, ligne de C-5) ; relevé par manette sur la CI de Windows, puis par C-5 et B6 sur une machine Windows (lectures, enregistrements, réveils du conducteur, images) | `input.gamepad.axis_change_floor_permille` monté par le joueur ou le jeu (l'image) ; `input.gameinput.wake_threshold_permille`, une fois sa référence lue (le réveil du fil, §3.9) |
| les fils propres du moteur d'exécution de GameInput (amendement 12, point 13) | Windows, dès le chargement de GameInput et jusqu'à la fin du processus | non écrit (GI12 : seul son fil de travail par défaut l'est) | non connu ; compté sur la CI de Windows (`task.thread.list`, fils vus) et par C-5 | écart déclaré au §13.1 |
| lecture de XInput au repos, par `t3dd-input-raw` | Windows, **en repli seulement** (GameInput absent) | toutes les `input.pad.rest_poll_ms`, **seulement tant qu'une manette XInput est branchée** et qu'aucune sortie ne présente | un réveil et un appel au système par période et par manette (non mesuré) | XInput n'a pas d'avis ; GameInput, qui en a, sert dès P2 (DEC-268) : ce réveil n'existe que dans le repli |
| fil `t3dd-input-pad` (gilrs) | Linux ; Windows, en repli seulement, tant qu'une manette que XInput ne voit pas est branchée ; macOS si on le force | toutes les `input.pad.idle_wait_ms`, pour lire son jeton d'arrêt (gilrs n'offre pas d'attente qu'un autre fil interrompe, G1) | un réveil par période (non mesuré) | une lecture des appareils du noyau en Rust sûr sous Linux (`evdev`, L1, avec l'arrêt par un descripteur à nous : l'option (b) de la question 5, **non retenue** : DEC-251 admet `libudev`) |
| fils de gilrs | Windows (en repli, tant que gilrs est lancé) ; macOS si on le force | Windows : toutes les **8 ms**, manette ou non (G2, GI10) ; macOS : sur événement | Windows : 125 réveils par seconde, tant qu'une telle manette est branchée (d'après son source, non mesuré) | GameInput, qui sert dès P2 (DEC-268) : ce réveil n'existe que dans le repli |
| système, à une application sans fenêtre (`window` éteint en marche) | toutes | ce que le système livre (activation, veille) : non lu | publié par `window_off_in_operation_costs_one_parked_thread` | — |

Ces exceptions sont dites au §13.1 (écart au seuil « aucun réveil ») avec leur coût ; C-5 les
compte une à une (§12).

**Tout ce qui est ouvert, branché ou abonné a une fin, et ce qui la fait.** Les fenêtres et les
appareils ont leur table d'états (§3.7, §3.9) ; le reste :

| Objet | Ouvert par | Fermé par | Ce qui le décompte |
|-------|------------|-----------|--------------------|
| une sortie et son fil de présentation | la surface créée (fenêtre avec surface, hors écran ; la sortie d'un casque a pour fil `t3dd-xr-frame`, ligne ci-dessous, amendement 2) | la destruction de la surface (fenêtre fermée ou retirée ; `present` arrêté, rechargé, ou arrêté par une perte de la carte ; fin du fil sur une erreur ou une panique, §3.7) : le fil détruit la surface (sous Apple, le fil principal, §3.6 : le fil de présentation la lui prête sans retour), rend le porteur de fenêtre, confirme, puis finit ; l'ordonnanceur le reprend par son jeton d'arrêt | `present.output.list` ; `task.thread.list` |
| les avis « image soumise » encore dans l'anneau d'une sortie qui se ferme | le nœud après `SubmitTask` | jetés à la fermeture : leurs images ne sont pas présentées et se comptent (`Lost(Recreating)`) | les comptes de la sortie |
| le lien d'affichage d'une surface (Apple) | `display_link` de la surface (`gpu.md` §3.20), sur le fil principal | invalidé avec la surface, sur le fil principal (surface prêtée, §3.6), quelle que soit la fin de la surface (§3.7) | `present.status` (chemin de l'horloge) |
| la boucle du chorégraphe (Android) | l'allumage de `present` sous Android | FN2 ; la case de l'état d'un rappel en attente reste prise jusqu'à son tir (PN4) | `task.thread.list` ; `present.status` (cases prises) |
| les observateurs et gestionnaires de GameController | FA1, à l'allumage d'`input` | FA2, à l'arrêt d'`input` (gestionnaires, puis observateurs, puis appareils) | `input.device.list` |
| les observateurs des écrans et de l'accessibilité (macOS) | FA4, à l'allumage de `window` | la destruction de `ScreenWatch`, sur le fil principal, à l'arrêt de `window` (PA10) | `window.status` |
| la boucle des entrées brutes et sa fenêtre cachée (Windows) | l'allumage d'`input` | `RawStop::stop`, puis désinscriptions (entrées brutes, avis d'appareils) et destruction de sa fenêtre (PW13, PW14, PW25) | `input.status` |
| le moteur d'exécution de GameInput, son répartiteur, sa poignée, ses deux rappels, ses appareils et lectures tenus (Windows ; amendement 12) | l'allumage d'`input` sous Windows, le chemin des manettes n'étant pas `off` (FW7) | à l'arrêt d'`input`, ou au changement du chemin des manettes, sur `t3dd-input-raw`, dans cet ordre : les deux rappels retirés (sur ce fil, hors d'une tranche de `Dispatch`, donc sans rappel en cours ni attente, GI12), les lectures et les appareils rendus, la poignée fermée, le répartiteur rendu, l'interface rendue ; **la bibliothèque n'est jamais déchargée avant la fin du processus** (invariant 1 du §10, PW47 : que plus aucun fil du moteur d'exécution n'exécute son code après la dernière interface rendue n'est écrit nulle part, GI12) : une réouverture la reprend par le même chemin (§3.9, « un seul moteur par processus ») | `input.gamepad.status` ; `task.thread.list` (fils de GameInput vus, encore après l'arrêt) |
| le fil des manettes et l'objet de gilrs | là où gilrs sert (§3.9) : l'allumage d'`input` sous Linux ; dans le repli de Windows, l'arrivée d'une manette que XInput ne voit pas | son jeton d'arrêt, lu au plus tard après `input.pad.idle_wait_ms` (arrêt d'`input`, ou retrait de la dernière telle manette sous Windows) ; un rallumage attend la fin de l'ancien fil ; **les fils propres à gilrs** : ce qui les arrête quand son objet est lâché n'est pas lu (G2) : le lot `entrees-L3` le lit, et l'essai `input_off_costs_nothing` compte à part les fils de gilrs encore vivants après l'arrêt ; s'il en reste, c'est un écart dit, pas un fil caché | `task.thread.list` ; `input.status` (« en arrêt », fils de gilrs vus) |
| la carte d'entrées, et la carte effective d'un joueur | son chargement en fond | remplacée à un point de service ; l'ancienne est rendue quand plus aucune frontière en cours **ni image en vol** ne tient son époque (§3.10) | `input.map.get` (version) |
| un prêt de la surface au fil principal (Apple) | le fil de présentation, pour un appel de la couche | la remise de la surface dans la case de retour ; à la destruction, la surface n'est pas rendue et le fil principal la détruit ; de même si le fil de présentation a fini pendant le prêt (mot « orpheline », §3.7) | `present.output.list` (surface prêtée) |
| le fil `t3dd-xr-frame` | `xr.session.create` | la fin de la session (son jeton d'arrêt) | `task.thread.list` ; `xr.status` |
| le minuteur réveillable (Windows) | le fil de présentation, si `present.wait.method` le prend | la fin du fil ; ses réveilleurs le gardent jusqu'au dernier (PW2) | — |
| la bibliothèque de l'horloge du compositeur | FW4 | la destruction de `CompositorClock` (PW20) | — |
| une session de casque | `xr.session.create` | `xr.session.destroy`, l'arrêt du module, la perte du runtime ; sous visionOS, la couche invalidée ; dans l'ordre de PX6 et de `gpu.md` §3.20 point 5 (la surface du runtime d'abord) | `xr.status` |

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | aucune donnée de jeu ici ; fenêtres, appareils et sorties sont des poignées générationnelles (`WindowId`, `InputDeviceId`) ; la seule possession partagée est celle de la fenêtre native, d'infrastructure, hors des données de jeu, une par fenêtre, visible (§3.7) | revue ; test `stale_window_handle_refused`, `device_slot_reused_with_new_generation` |
| D2 | oui | rien du jeu ne passe par le fil principal, qui ne fait que recevoir ; l'échantillonnage et la lecture de l'image sont des nœuds du graphe, sur les workers ; les fils de ce design dorment (`Sleeping`) et ne retirent aucun worker | revue ; `task.thread.list` ; `pump_runs_no_engine_task` |
| D3 | oui | aucune attente entre simulation, préparation et carte graphique ; la borne des images en vol par les compteurs, jamais par une attente (§3.12, §5) | `no_wait_on_frame_threads_for_present` (aucun appel bloquant sur un worker, sur le backend de référence) ; `bench/pacing` |
| D4 | oui | anneaux, cases et tables réservés ; aucune allocation de notre code en régime (§6) | tests d'allocation `input_path_allocates_nothing`, `gameinput_path_allocates_nothing` (amendement 12), `present_loop_allocates_nothing`, `image_glance_allocates_nothing` (C-2) |
| D5 | non | sans objet : aucune réflexion à l'exécution ici ; les commandes et réglages sont déclarés par les macros de P1 | — |
| D6 | oui, en partie | les variantes de la passe finale (une par profil) et le noyau du verrou GPU sont compilés au chargement (contrat au §3.13) | compteur de `gpu.pipeline.status` après un changement de profil HDR en marche (`hdr_profile_change_compiles_nothing`) |
| D7 | non | sans objet : ce design ne dessine rien | — |
| D8 | non | sans objet : les coupures sont à `render-graph.md` ; la petite soumission de la présentation suit `gpu.md` | — |
| D9 | non | sans objet : aucun script ; la carte d'entrées est une donnée, sans logique | — |
| D10 | oui | la carte d'entrées se recharge à chaud, sans relancer ; le mode, le plafond, le profil se changent en marche | `input_map_reload_keeps_held_keys` ; `present_mode_change_without_restart` |
| D11 | oui, en partie | le jeu lancé par l'éditeur est un processus à part ; ses entrées lui arrivent par injection, son image par surface partagée (§3.16) | essai de P8 ; ici `injected_input_takes_the_real_path` |
| D12 | oui | une entrée devient une commande de jeu estampillée (joueur, source, numéro), le chemin du réseau dès P1 (`commandes.md` §3.16) ; plusieurs joueurs sur une machine par l'attache de leurs appareils et leurs lignes propres | `two_local_players_two_sources` ; rejeu `input_replay_is_exact` |
| D13 | oui | aucune lecture de fichier sur un fil de l'image : la carte se lit en travail de fond | revue ; `input_map_load_off_frame` |
| D14 | oui | trois petites crates en couche 2 et des frontières minces ; aucun générique public ; winit et gilrs derrière nos types | `dev.crate_graph.check` ; C-1 sur `t3dd_input` (crate feuille) |
| D15 | oui | **le cœur du design** : entrée lue à la frontière et au début de l'image, par le même chemin pour tous les genres, chaque borne écrite depuis l'arrivée (§3.10) ; caméra relue avant la soumission ; une image en vol par défaut quand le travail tient ; FIFO piloté sur le signal réel de l'écran ; cadence lue ; aucun lissage par défaut | **C-7** `bench/latence` ; **C-6** `bench/pacing` ; `input_age_same_for_every_kind` |
| D16 | oui | sans image neuve, rien n'est préparé ni présenté ; signaux de l'écran en pause ; fenêtre occultée sans image ; aucune relecture des écrans au repos ; les seuls réveils au repos sont ceux de la table du §6, chacun dit avec son coût | C-5 `bench/scene-immobile-gpu` (0 présentation sans image neuve ; réveils comptés un à un) ; `idle_present_thread_sleeps` |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `LAT-F1` barrière à chaque image, une image de rendu et deux de recouvrement | aucune barrière : borne des images en vol par compteurs, une par défaut quand le travail tient, deux sinon, choisie à chaud (§3.12) | C-7 par nombre d'images en vol ; B1 |
| `LAT-F2` entrée lue une fois par image, jamais relue | lue à chaque frontière de pas et relue au début de l'image, puis avant la soumission (§3.10, §3.11) | `bench/latence` ; marqueurs (trois heures d'entrée par image) |
| `LAT-F3` événements différés vidés après la simulation sous macOS et Linux | un seul chemin pour tous les événements, consommé **avant** l'application des actions du pas (§3.10) | `input_age_same_for_every_kind` ; B6 |
| `LAT-F4` synchronisation par bascule inopérante | le rythme vient du vrai signal de chaque plateforme, et le chemin pris se lit ; un chemin sans signal se dit (`present.path.list`) | `present.path.list` sur chaque backend de CI ; B1 |
| `LAT-F5` boîte aux lettres présentée comme synchronisation, pilote naïf | `fifo_paced` par défaut ; `mailbox` seulement en repli visible (§3.13) | `present.status` (mode et raison) ; B2 |
| `LAT-F6` plafond sans phase, processeur brûlé | pas entier de la cadence de l'écran, ou plage variable moins une marge mesurée ; attente active bornée par un budget (§3.12) | C-6 ; B5 |
| `LAT-F7` attentes sans délai | toutes bornées, comptées, dites (§3.13) | `every_present_wait_is_bounded` |
| `LAT-F8` latence mesurable seulement avec un fournisseur, rien sous Metal | marqueurs du moteur sur toutes les plateformes, Metal compris (§3.14) | `bench/latence` sur Metal |
| `LAT-F9` aucune mise à jour tardive de la caméra | trois lectures, la seconde par défaut (§3.11) | `camera_relatched_before_submit` ; `bench/latence` (latence de la caméra contre celle du personnage) |
| `LAT-F10` allocations par image | aucune (§6) | C-2 |
| `LAT-F11` image complète sans changement | rien sans image neuve (§3.12) | C-5 |
| `LAT-F12` carte graphique vidée au redimensionnement | jamais : recréation hors de l'image, ancienne chaîne retirée (`gpu.md` §3.20) | `resize_never_waits_for_gpu_idle` |
| `LAT-F13` mode changé en silence par un état du jeu | aucun état du jeu ne change le mode ; tout changement se dit (§3.13) | `present_mode_change_is_announced` |
| `LAT-F14` cadence supposée à 60 Hz | lue sur chaque écran, suivie (§3.8) | `display_rate_read_not_assumed` (écran simulé à 144 Hz sur le backend de référence) |
| `LAT-F15` lissage de souris par défaut | éteint par défaut ; choisi dans le profil de source, par joueur (§3.10) | `mouse_smoothing_off_by_default` |
| `LAT-F16` image perdue non signalée sous Metal | comptée avec sa raison, sur tous les chemins (§3.13) | `lost_image_is_counted_with_reason` |
| `LAT-F17` souris brute sur le fil de jeu sous Windows | entrées brutes sur un fil dédié, lues par lots (§3.9) | B6 (souris à 8 000 Hz : temps processeur du fil, et des workers) |

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins du §3.5. Identifiants
de `docs/regles/03-techniques-de-pointe.md`.

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-LAT-1` présentation : FIFO piloté à l'heure par défaut, MAILBOX en repli visible (amendé, DEC-158) | MUST | oui | `fifo_paced` par défaut, choix par capacité, mode effectif lisible (§3.13) | à mesurer ici (B2) ; ailleurs conçu sans être mesuré |
| `T-LAT-2` deux images en vol au plus, 1 ou 2 à chaud | MUST | oui | `present.images_in_flight = auto`, règle et hystérésis (§3.12) | à mesurer ici (B1) |
| `T-LAT-3` entrées brutes lues au plus tard ; late latching de la caméra | MUST | oui, et en écart pour la partie « à l'exécution » | frontière et début d'image (§3.10) ; verrou avant la soumission par défaut ; le verrou à l'exécution par la carte est écrit, pris quand sa règle est lue (§3.11) : **écart au §13.1** tant qu'il ne l'est pas | à mesurer ici (`bench/latence`) |
| `T-LAT-4` limiteur précis, attente en deux temps, sans valeur magique | MUST | oui | cadence visée par pas entier ou plage moins marge ; attente active bornée par un budget, marge tirée de la précision mesurée (§3.12) | à mesurer ici (B5) |
| `T-LAT-5` Reflex et Anti-Lag 2 par le pilote | MUST | oui | module `vendor_latency`, extensions de Vulkan par `gpu.md` F31, bibliothèques de Direct3D 12 chargées après lecture des licences (§3.15) | conçu sans être mesuré (aucun équivalent Apple) |
| `T-LAT-6` aucune compilation, allocation ni entrée-sortie bloquante pendant l'image | MUST | oui | §6 ; carte lue en fond ; variantes de la passe finale au chargement | à mesurer ici (C-2) |
| `T-LAT-8` pilote de rythme fondé sur l'heure réelle d'affichage | MUST | oui | `PacingClock` par plateforme (§3.12) | à mesurer ici (B1) |
| `T-LAT-9` attendre le système avant de lire l'entrée ; profondeur 1 ou 2 à chaud | MUST | oui | le signal de l'écran précède le départ de l'image, qui relit l'entrée (§3.12) | à mesurer ici (B2) |
| `T-LAT-10` entrée sur un fil dédié, datée, ordonnée, consommée à la frontière, relue au début de l'image ; aucun lissage ; test d'âge | MUST | oui | producteurs à anneaux (§3.9), frontière et lecture d'image (§3.10) ; le fil principal **est** le fil d'entrée des événements de fenêtre, dédié à cela | à mesurer ici (B6) |
| `T-LAT-11` fréquence variable : plafond calculé, jamais sous la plage ; écrans jusqu'à 480 Hz | MUST | oui | §3.12 | à mesurer ici (ProMotion, C-6) |
| `T-LAT-12` HDR par profils, tonalité au pic réel, blanc de papier | SHOULD | oui pour la détection, les profils, la reconfiguration et le blanc ; la passe de tonalité en P3c | §3.13 | vérifié à l'écran ici dès que la passe existe |
| `T-LAT-13` une seule interface de basse latence, marqueurs toujours posés | MUST | oui | `LatencyAssist`, chemin `engine` partout (§3.15) | à mesurer ici (B1) pour `engine` |
| `T-LAT-14` reprojection de rotation, éteinte par défaut | SHOULD | oui, écrite et éteinte | §3.11 ; demande le chemin `compose` | B3, après le premier shader |
| `T-LAT-15` images rendues et images affichées comptées à part | MUST | oui | compteurs du §3.13 | à mesurer ici |
| `T-LAT-16` latence par les marqueurs du moteur sur tous les chemins ; erreur d'animation ; export PresentMon | MUST | oui | §3.14 ; protocole de C-7 au §12 | à mesurer ici (Metal) |
| `T-CPU-17` attente précise propre à chaque plateforme | SHOULD | oui (fil de présentation) | `present.wait.method` ; minuteur réveillable de Windows dans la frontière, pris si B1 le demande | macOS à mesurer ici (B5) |
| `T-CPU-21` mode `follow_sim` | SHOULD | oui | `may_follow_sim` (§3.12) ; défaut par la mesure (TM-P1) | à mesurer ici |
| `T-JEU-11` couche d'intentions, carte d'entrées en données | MUST | oui, part de P2 | §3.10 : les gestes des éléments deviennent directement des commandes de jeu datées par pas ; la carte est une donnée rechargeable ; remappage par commandes | essais ; `prep-entrees-intentions` ; B10 |
| `T-JEU-13` échantillon relu au dernier instant ; une interface par plateforme | SHOULD | oui | §3.9, §3.10 | à mesurer ici (B6) |
| `T-NON-47` ni les noms ni le découpage d'une bibliothèque d'entrées qui suit le moteur étudié | à ne pas faire | tenu, et montré | §3.10, table « La forme retenue » : aucun objet « action » (la cible est la commande déjà déclarée) ; aucune pile de contextes (des situations en drapeaux, choisies par un test de masque, la plus précise l'emportant) ; aucune chaîne de modificateurs par liaison (un profil de source à champs fixes par manche et par joueur) ; aucun déclencheur évalué à chaque image (des gestes reconnus sur l'élément, à l'heure des événements) ; les ambiguïtés refusées au chargement ; chaque choix a sa raison et ce qu'il fait mieux, dans la table | revue de conformité ; B10 |
| `T-NON-51` une dépendance de manettes non vérifiée contre `deny.toml` | à ne pas faire | tenu | chaîne de gilrs relue (§10) ; la bibliothèque système de Linux posée en question ; GameInput (amendement 12) : aucune crate de plus (les liaisons sont écrites dans la frontière, sur `windows` 0.62.2, déjà dans `Cargo.lock`) ; la licence de son moteur d'exécution, hors de `deny.toml` parce qu'il n'est pas une crate, lue (GI2) et posée en question au mainteneur (question 9 du §13.4) | — |
| `T-UI-7` réglages système d'accessibilité lus | MUST | **en partie** : Windows, macOS et iOS en P2 ; Linux et Android écrits, sans lot en P2 (écart au §13.1) | faits `platform.a11y.*` de `reglages.md`, et `platform.a11y.screen_reader` demandé (§3.18) | conçu ; macOS non vérifié |
| `T-UI-9` manette, tactile, saisie de texte | MUST | **en partie** : manette, toucher et texte de bureau en P2 ; texte sous iOS et Android, stylet partout : chemins écrits, sans lot en P2 (écart au §13.1) | §3.9 ; table des chemins, lignes `[pen]`, `[text]` | conçu ; macOS à mesurer ici |
| `T-XR-4` rendu fovéal par le matériel, suivi du regard | SHOULD | pour sa part : le regard arrive comme un genre d'enregistrement, jamais journalisé ; la fovéation est à P3 | §3.17 | conçu |
| `T-XR-9` mélange avec les caméras du casque | NICE | écrit et bloqué sans casque : le mode de mélange du runtime se lit et se choisit (`xr.blend_mode`) | §3.17 | conçu sans être mesuré |
| `T-NON-8` chemins maison sur la carte graphique, graphes de travail au cœur | à ne pas faire | sans objet ici, tenu : ce design n'écrit aucun chemin sur la carte graphique ; la reprojection et le verrou à l'exécution passent par la passe composée et un noyau de `shaders-et-pipelines.md` | §3.11 | — |
| `T-NON-21` fovéation pilotée par le regard, reprojection à six degrés de liberté | à ne pas faire avant le conseil | tenu : ni l'une ni l'autre n'est écrite ; la reprojection est de rotation seule | §3.11, §3.17 | — |
| `T-EDI-6` une surface et un rythme par fenêtre, rien au repos | MUST | oui, part de P2 | §3.16 | `prep-editeur-fenetres` (P3b) |
| `T-XR-1` module `xr` | MUST | oui, écrit et bloqué sans casque ; la liaison graphique est écrite par `gpu.md` (amendement 7, F33), bloquée carte par carte d'ici la lecture de ses lignes d'audit (amendement 2) | §3.17 | conçu sans être mesuré |
| `T-XR-2` chemin visionOS (DEC-184) | MUST | **écrit et bloqué** (amendement 2) : visionOS au plancher (DEC-252) ; textures et boucle d'une image dans la frontière Metal de `gpu.md` (F34, lot `metal-pont-xr`) ; la part de ce design au §3.17 (lot `xr-L2`) ; la réception de la couche par une application en Rust **non établie** : écart au §13.1 | §3.17, §13.1 | conçu sans être mesuré ni compilé |
| `T-XR-5`, `T-XR-6`, `T-XR-7` rotation seule ; regard et mains jamais journalisés ; latence de la pose à la soumission | SHOULD, MUST, SHOULD | oui | §3.17 | conçu |
| `T-PV-4`, `T-PV-5` barrière de présentation de grappe | MUST, SHOULD | écrite et bloquée ; usage en P9c | §3.13 | conçu sans être mesuré |
| `T-NON-4` décalage de position avec remplissage | à ne pas faire | tenu | rotation seule (§3.11) | — |
| `T-PIL-2` mode sans fenêtre | MUST | oui | §3.19 | à mesurer ici (CI) |
| `T-RND-11` génération d'images, comptée à part | SHOULD (P3) | point d'accroche seulement | `frame_generation()`, compteurs rendus et affichés (§3.12, §3.13) | P3 |

### État de l'art

Règle : `docs/regles/03-techniques-de-pointe.md`, « État de l'art à chaque design » (DEC-070).
Sources lues le 2026-11-27 (§3.2) ou reprises de l'étude verrouillée, dont les repères sont
gardés.

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| lien d'affichage de Metal (image donnée, échéance de rendu, heure d'affichage estimée) | A3, Apple, macOS 14 et iOS 17 (2023), page lue le 2026-11-27 | une image démarrée tard et présentée à temps : latence ; cadence suivie sur ProMotion : régularité | oui | B1, B2 ; C-6, C-7 |
| heures de présentation de Vulkan, heure cible « pas avant » | K1, Khronos, ratifiée, révision du 2024-10-09 | rythme sur l'heure réelle, sans pilote naïf (contre LAT-F5) | oui | B2 (pilote réel requis) |
| attente de présentation 2 | K2, Khronos, ratifiée, 2025-05-30 | borne de la file sans attente aveugle | oui | B1 |
| maintenance des chaînes d'images (changer de mode sans recréer, rendre une image acquise) | K3, Khronos, ratifiée, 2025-03-31 | changement de mode sans recréation, donc sans saccade | oui, demandé à `gpu.md` | B2 |
| FIFO « le plus récent prêt » | K4 (S34), Khronos, 2024 | avec une heure visée, l'image la plus récente prête à chaque balayage, sans déchirure | oui, dans `fifo_paced` | B2 |
| chaîne d'échange de composition à heure cible, Windows 11 | M3, Microsoft | présenter à l'heure visée sous Windows, ce que DXGI n'offre pas | oui, demandé à `gpu.md`, chemin de Windows 11 | conçu sans être mesuré |
| horloge du compositeur, Windows 11 | M4, Microsoft | signal de rythme en fenêtré ; occultation dite | oui (frontière de Windows) | conçu sans être mesuré |
| chorégraphe à chronologies, Android 13 (API 33) | D1, Android | choisir la chronologie qu'on peut tenir ; heure d'affichage attendue | oui (frontière d'Android) | conçu sans être mesuré |
| entrées brutes tamponnées pour les souris à haute fréquence | M2 (S31), Microsoft, mise à jour 2026-03-18 ; S32 (souris à 8 000 Hz) | moins de processeur par événement, aucune perte | oui | B6 |
| GameInput sur PC (heures d'entrée du système, une API pour clavier, souris, manettes ; historique d'une demi-seconde par appareil ; répartition des rappels à la main ; moteur d'exécution livrable à côté du jeu depuis 4.0) | GI1 à GI9, Microsoft (NuGet 4.1.315 du 2026-11-23 ; pages du 2025-10-21 au 2026-10-29, lues le 2026-11-30) ; en-tête et bibliothèque statique sous MIT depuis 3.5 | sous Windows, une manette datée par le système, sans appui perdu de ce que l'appareil rapporte, sans réveil au repos de notre fait ; une API commune avec Xbox | **oui, pour les manettes, dès P2** (DEC-268, amendement 12) ; le clavier et la souris restent aux entrées brutes (§11) ; sur Xbox, c'est l'API du kit ; **pendant P2, le repli sert vraisemblablement sur la plupart des machines Windows** (§13.1) | B6 et C-5 sur une machine Windows ; d'ici là, conçu sans être mesuré, compilé et essayé par la CI de Windows (aux portes ; avant chaque fusion seulement si la question 10 est tranchée (a), §13.1) |
| la synchronisation des entrées de GameInput (« Dynamic Latency Input ») | GI8 (sommaire des sujets avancés, page non lue en entier) | moins de latence sur les appareils qui la portent | **non lue** : à lire par le lot `entrees-gameinput`, puis pesée par B6 | B6 |
| horodatage des événements dans winit | W7, demande de fusion n° 4562, brouillon (2026-07-04) | heure du système pour tous les événements de fenêtre | **plus tard**, quand une version publiée la portera : `input.os_timestamp = auto` la prendra | B6 |
| Reflex 2 « Frame Warp » (déplacement de l'image finie juste avant l'envoi, trous remplis) | S9, NVIDIA, 2025-01-06 ; S10 | latence de la caméra | **non** pour le déplacement de position avec remplissage (brevets, T-NON-4) ; la rotation seule est la reprojection écrite et éteinte (§3.11) | B3 |
| couche de latence ouverte qui offre les extensions de Reflex et d'Anti-Lag sur toute carte | S14, 2026-05-18 | le principe du pilote de rythme hors du pilote | **non** comme dépendance (trop neuve, licence non donnée) ; son principe est celui de notre chemin `engine` | B1 |
| late latching (le GPU relit la pose dans un petit tampon à l'exécution) | S28, Meta | caméra relue au plus tard | oui, chemin `gpu` écrit, pris quand sa règle est lue (§3.11) | B3, `bench/latence` |
| erreur d'animation | S29b, PresentMon 2.0, 2024 | régularité vue, pas seulement la moyenne | oui (§3.14) | C-6 `bench/pacing` |
| variation régulière du temps d'image perçue | S30c, SIGGRAPH 2024 | justifie C-6 et la cadence en pas entier | oui (§3.12) | `bench/pacing` |
| plafond quelques images sous le haut de la plage variable | S18, Blur Busters (résumés seulement) | pas de latence de file du pilote au haut de la plage | oui, marge **mesurée** (§3.12) | B4 |
| une table de raccourcis à conditions sur des clés de contexte, sans pile (éditeurs de code) ; des boutons de face nommés par leur position (SDL3) | I5, Visual Studio Code ; I4, SDL3 (pages lues le 2026-11-27) | aucune résolution de priorité à l'exécution, un coût qui suit les événements ; une carte qui vaut pour toute manette à quatre boutons de face | oui, sous nos noms (situations, éléments par position, §3.10) | B10 |
| blanc de référence HDR à 203 cd/m² | H1, UIT-R BT.2408 (2017 ; édition de mars 2026), W3C (2026-09-07) | interface ni terne ni éblouissante en HDR : C-11 | oui, défaut du blanc de papier quand le système ne le donne pas | B7 |

### Notions tirées de Trillion3D

Aucune étude de `docs/references/` n'est listée pour ce design par `docs/regles/11-trillion3d.md`.
Une notion vient de l'étude de l'export web (`trillion3d-export-web.md`, EX-17), pesée ici :

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| les entrées d'un projet par **actions nommées** (axes, boutons) liées aux contrôles dans des données (cartes `.input.json`), pas par touche | **retenu** comme principe (des cibles nommées liées à des contrôles dans des données), avec notre forme (lignes vers des commandes, profils de source, situations, gestes) et notre format ; la correspondance avec les cartes de Trillion3D se fait à l'export (T3D-7) | `input_map_round_trips` ; l'export (P8b) |
| la boucle du web cadencée par la page, l'heure d'affichage non demandable | **sans objet en natif** : le natif a ses signaux d'écran ; à l'export, voir ci-dessous | — |

### Export web

Ce que ce système devient quand le jeu part vers le navigateur. Le natif n'est jamais bridé.

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| fenêtres | réduite | une seule : le canevas de la page ; plein écran par la demande du navigateur ; plusieurs fenêtres : refusées à l'export avec leur nom |
| clavier, souris, toucher | gardée | événements de pointeur et de clavier du navigateur ; souris brute par le verrou du pointeur ; heure de l'événement du navigateur |
| manettes | gardée | API Gamepad du navigateur, interrogée à l'échantillon |
| carte d'entrées | gardée | chemin 1 : convertie en carte de Trillion3D ; chemin 2 : la même donnée |
| rythme, heure visée | réduite | `requestAnimationFrame` cadence ; aucune heure visée ; l'export le dit |
| images en vol, mode, fréquence variable | perdue | le navigateur décide ; dit à l'export |
| limiteur | réduite | pas entier de la cadence de la page |
| HDR | réduite | selon le navigateur (canevas étendu : non vérifié) ; repli SDR dit |
| marqueurs de latence | réduite | heures de la page seulement ; aucune heure d'affichage rapportée |
| outils des fabricants | perdue | dit |
| `xr` | perdue en P2 | dit ; une voie WebXR se décide en P8b |
| réglages d'accessibilité | réduite | requêtes de média de la page (préférence de mouvement réduit) |

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Domaines `window`, `input` (réservé à ce module,
`commandes.md` §3.18.1), `present`, `vendor_latency`, `xr` : le nom de chaque module
(`commandes.md` §9.3). Classes d'effet de `commandes.md` (`observe`, `control`, `edit`, `persist`,
`destroy`, `external`, `admin`). Tous les verbes sont dans la liste fermée (`status`, `list`, `get`,
`create`, `set`, `destroy`, `reread`, `simulate`, `validate`, `reload`, `read`, `export`, `add`,
`remove`, `clear`, `wait`). Une
commande qui exige une fenêtre rend `unsupported_in_mode` dans un hôte sans fenêtre, avec la raison
(`commandes.md` §3.13). Chaque commande déclare dans son catalogue chacun des codes de refus et d'avertissement de son module que sa ligne nomme ci-dessous, les codes généraux du registre (`command.*`) étant déclarés par le registre : un agent les lit par `command.describe` (amendement 8 point 94). **Changer le mode, le limiteur, les images en vol, le profil HDR** se fait
par `setting.set` sur les réglages ci-dessous : ce sont des commandes, et il n'y a pas de second
chemin ; `present.status` en rend la valeur **effective** et sa raison.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `window.status` | — | module (allumé, bloqué et sa raison), classe du fil principal posée et relue, nombre de fenêtres, d'écrans, voie de l'avis des écrans (avis du système, ou événements et réveil), places libres des anneaux de demandes et d'avis | `observe` | non | — |
| `window.list` | `cursor?`, `limit?` | fenêtres : identifiant, titre, taille, échelle, mode, écran, drapeaux (focus, occultée, réduite, cachée), état de la surface, nombre de porteurs | `observe` | non | — |
| `window.get` | `id` | une fenêtre : tout ce qui précède, curseur, saisie de texte, zone sûre (ou absente, avec sa raison) | `observe` | non | — |
| `window.create` | `title?`, `size_px?`, `mode?`, `display?`, `decorations?`, `ime?` | identifiant de la fenêtre, ou refus nommé (`window.table_full`, `window.no_display`, `window.system_refused`) | `control` (appliqué par le fil principal au tour suivant) | non | `window.created` |
| `window.set` | `id`, au moins un de `title`, `size_px`, `position_px`, `mode`, `cursor`, `cursor_icon`, `ime`, `decorations`, `visible`, `minimized`, `maximized`, `focus`, `attention` | valeurs appliquées (le système peut en ajuster ou en refuser : la taille rendue est celle qu'il a donnée ; une demande de focus refusée le dit, `window.focus_refused`) ; les valeurs d'avant des champs posés | `control` | **oui** (DEC-270 ; `commandes.md` amendement 43 point 73) : `undone_by = "window.set"` avec les valeurs d'avant, que le résultat rend (le système peut de nouveau en ajuster) | `window.resized`, `window.moved`, `window.mode_changed`, `window.visibility_changed`, `window.focus_changed` |
| `window.destroy` | `id` | détruite (la surface d'abord) ; son titre, sa taille, son mode, son écran et ses drapeaux | `control` (aucune donnée gardée n'est perdue) | **oui** : `undone_by = result` : `window.create` avec ce que le résultat rend, une fenêtre équivalente sous un identifiant neuf | `window.destroyed` |
| `window.display.list` | — | écrans : clé, nom, position, taille, échelle, cadence nominale (rationnelle), plage variable, capacités HDR, carte graphique | `observe` | non | — |
| `window.display.get` | `key` | un écran, et ses modes vidéo | `observe` | non | — |
| `window.display.reread` | — | écrans ajoutés, retirés, changés | `control` | non | `window.display.added`, `window.display.removed`, `window.display.changed` |
| `input.status` | — | producteurs (état, nom du chemin d'un kit, places libres, débordements, source d'heure, heures refusées, heures relevées, événements refusés pour leur appareil ou leur élément, doigts au-delà des places ; pour la file d'injection : la porte ouverte, ses places libres, les injections acceptées, les événements que la file pleine n'a pas pris, les heures relevées par la frontière, et la source d'heure `command`, amendement 8 point 80), échantillonneur (piste, dernier pas, enregistrements par pas : p50 et p99), carte (chargée, version, refus), chemins pris (souris, manettes, heure) | `observe` | non | — |
| `input.device.list` | `kind?` | appareils : identifiant, genre, nom, chemin (winit, entrées brutes, GameInput, gilrs, XInput, GameController, injection), état, joueur et source liés | `observe` | non | — |
| `input.device.get` | `id` | un appareil : description, boutons tenus, axes, sommes ; un identifiant d'appareil donné en argument (`id` ici, `device?` d'`input.state.get` et de chaque événement d'`input.event.simulate`) est le texte de sa poignée, `<case>v<génération>`, tel qu'`input.device.list` l'écrit, de 1 à `t3dd_base::RAW_HANDLE_TEXT_BYTES` octets (21) ; le schéma lit cette borne, et la vérification du registre refuse un texte plus long (`command.invalid_arguments`) avant la commande | `observe` | non | — |
| `input.state.get` | `device?`, `player?` | l'état courant (boutons tenus, axes, sommes) et la dernière heure | `observe` | non | — |
| `input.event.simulate` | `events` (au plus `input.inject.max_events` par appel) : pour chacun `kind`, `code`, `value`, `device?`, `window?`, `at_ns?`, `phase?`, `pressure?`, `text?` (au plus `TEXT_ARG_MAX_BYTES` caractères, sinon `command.invalid_arguments` avant la commande, amendement 8 point 83) | identifiants d'injection, nombre accepté ; l'appel se vérifie dans cet ordre, et rien n'est injecté s'il est refusé : plus de `input.inject.max_events` événements dans l'appel, refus `command.limit_exceeded`, le code général du registre ; puis chaque événement, dans l'ordre de l'appel : ses refus nommés (`input.unknown_code`, `input.unknown_device`, `input.kind_not_injectable`, `input.missing_argument`, `input.time_out_of_range`, `input.value_out_of_range`), et, pour un texte qui demande à lui seul plus de morceaux que cette borne, `input.text_too_long` ; et, dès que le total des morceaux (un texte comptant un événement par morceau) dépasse la borne, `command.limit_exceeded` ; le premier refus rencontré est rendu ; à la file pleine, l'événement qui ne tient pas et ceux qui le suivent dans l'appel ne sont pas injectés : la réponse dit ceux qui sont passés (`accepted`, `injections`) et porte l'avertissement `input.ring_full` ; si rien n'est passé, la réponse est `unchanged`, avec le même avertissement | `control` : écrit dans l'anneau d'injection ; **le même chemin que l'entrée réelle** (§3.10) | non | — |
| `input.map.get` | `player?` | la carte effective (les lignes du projet, celles du joueur, ses profils de source), ses situations vraies, la version | `observe` | non | — |
| `input.map.validate` | `path` ou `text` | erreurs nommées, ou « valide » ; rien n'est appliqué | `observe` | non | — |
| `input.map.reload` | — | carte relue et appliquée au point de service suivant, ou refusée (l'ancienne reste) | `control` (travail de fond) | **oui** : quand le fichier a changé depuis sa lecture, le travail de fond qui le relit garde d'abord la version que la mémoire tient, en copie d'origine `discarded` (`commandes.md` amendement 43 point 68 (c) ; la règle de `scene.reload`) ; `undone_by = result` : `backup.restore` de cette copie, puis `input.map.reload` | `input.map.reloaded`, `input.map.refused` |
| `input.situation.set` | `player`, `on?` (noms), `off?` (noms) | les situations vraies du joueur, appliquées à la frontière suivante, et celles d'avant ; refus nommé (`input.unknown_situation`) | `control` | **oui** : `undone_by = "input.situation.set"` avec les situations d'avant, que le résultat rend | `input.situation_changed` |
| `input.command.list` | `player?` | les commandes d'entrée que la carte peut viser : nom, genre de valeur, et les lignes qui la visent pour ce joueur (ce que lit un menu de remappage) | `observe` | non | — |
| `input.row.set` | `player`, `command`, `slot?`, `situations?`, `element`, `gesture?` | la ligne du joueur posée (remplace celle de même cible, même emplacement, mêmes situations) ; vérifiée contre la carte avant d'être écrite ; refus nommé (`input.map.kind_mismatch`, `input.map.ambiguous_rows`, `input.map.player_rows_full`, `input.player_has_no_profile`) | `persist` : écrit `input.map.player_rows@user:<profil du joueur>` par `setting.user.set` (copie gardée) | **oui** : `undone_by = "backup.restore"` (la copie gardée par `replace_files`, son rang rendu par le résultat ; le registre de réglages relit le fichier remis) | `input.map.player_changed` |
| `input.row.remove` | `player`, `command`, `slot?`, `situations?` | la ligne du joueur retirée (la ligne du projet revient) ; refus `input.player_has_no_profile` | `persist` (idem) | **oui** : idem | `input.map.player_changed` |
| `input.row.clear` | `player` | toutes les lignes et tous les profils du joueur retirés : la carte du projet revient ; refus `input.player_has_no_profile` | `persist` (idem ; copie gardée, récupérable) | **oui** : idem | `input.map.player_changed` |
| `input.shape.set` | `player`, `element`, au moins un de `dead_inner`, `dead_outer`, `radial`, `sensitivity`, `curve_exponent`, `invert`, `smoothing_ms` | le profil de source du joueur posé ; bornes vérifiées ; refus `input.player_has_no_profile` | `persist` : écrit `input.map.player_shapes@user:<profil du joueur>` (idem) | **oui** : idem | `input.map.player_changed` |
| `input.element.wait` | `player?`, `timeout_ms` (au plus `input.element_wait_max_ms`) | le prochain élément touché (par un appareil de ce joueur), avec son geste, ou `timed_out` ; rien n'est appliqué au jeu pendant l'attente pour cet élément | `control` (elle change ce que le joueur envoie au jeu le temps de l'attente ; travail de fond borné, ne bloque aucune image) | non | — |
| `input.age.get` | `window_ms?` | âge des entrées à la frontière et au début de l'image, par genre : p50, p99, maximum | `observe` | non | — |
| `input.gamepad.status` (amendement 12) | — | le chemin qui sert les manettes (`gameinput`, `fallback`, `gilrs`, `game_controller`, `off`) et pourquoi (`native`, `forced`, `no_runtime`, `api_refused`, `wrong_machine`, `load_failed` avec son code, `fallback_blocked`) ; sous Windows, le moteur d'exécution de GameInput pris (origine : `system`, `installed`, `beside_game` ; version de fichier ; version d'API) ou la raison de son absence, chaque candidat essayé et la raison de son refus, et `runtime_fixed_for_process` quand une réouverture en demandait un autre ; `input.gamepad.fallback` et son effet ; la façon dont le fil est réveillé (`handle`, ou `aimed` et pourquoi : seuil de réveil, poignée déclarée bloquée) ; le seuil de réveil effectif (ou bloqué, et pourquoi) et le plancher de changement des axes ; l'erreur de la paire d'horloges (p99) ; les comptes : lectures perdues de l'historique (`pad_history_lost`), changements que XInput n'a pas vus en repli (`pad_change_unseen`), lectures et réveils depuis l'allumage, passages vides de suite (retour d'attente immédiat ou `Again`), tranches de `Dispatch` reprises sans attendre, changements d'axe retenus sous le plancher ; les manettes par chemin | `observe` | non | — |
| `present.status` | `output?` | mode effectif et sa raison, images en vol (demandées, effectives), cadence (de l'écran, visée, m, plage variable, plafond), profil HDR et blanc de papier, chemin de l'horloge, départ tardif (travail prévu, marge, avance du dernier départ), précision de l'attente, comptes (rendues, présentées, affichées, perdues par raison, après l'heure ; sous Apple, réglages du lien refusés par code, `link_setting_refused`, et réessayés, `link_setting_retried`, et heures visées refusées par la frontière, `target_time_refused`, §3.6, §3.13 ; reprises d'une sortie, `restarts`, et, pour une sortie `failed`, sa cause et la commande qui la relance, §3.7) ; **par étage (amendements 10 et 11)** : la raison de la dernière image (`changed_step`, `interpolating`, `input`, `activity`, `request`, `dated_request`, `continuous` ; lue de `frame.status`, `frame.md` amendement 22 point 2), au repos ou non et depuis quand, l'état du signal (`running`, `dated` avec l'heure attendue, `paused` et pourquoi : repos, occultation), les mises au repos et les reprises comptées, et les places de `OutputActivity` (détenteur, module, prises tenues, génération ; la même table que `frame.output.activity.list`) | `observe` | non | — |
| `present.path.list` | — | chaque ligne de la table des chemins : chemin pris, forcé ou bloqué, et la raison | `observe` | non | — |
| `present.output.list` | — | sorties : fenêtre, hors écran ou casque ; fil de présentation ; état de la sortie (`running`, `releasing`, `creating`, `failed` avec le code de l'erreur ou le message de la panique et le nombre de reprises faites, §3.7) | `observe` | non | — |
| `present.output.reread` | `output` | capacités relues (formats, espaces, HDR) ; surface reconfigurée hors de l'image si elles ont changé | `control` | non | `present.hdr_changed` |
| `present.output.restart` | `output`, `reason?` (`failure`) | la sortie en échec relancée : fil neuf, surface neuve par la règle d'ordre du §3.7, une image ; lancée de dehors (sans `reason`), son compte de reprises repart d'une base posée (le total reste lu, amendement 13) ; posée en interne par le fil d'une sortie qui finit (`reason = failure`), elle avance ce compte d'un et n'est posée que tant qu'il est sous `present.output.max_restarts` ; sans effet sur une sortie qui marche, et dit (§3.7) | `control` | non (amendement 13) : lancée de dehors, elle pose une **base** pour le compte qui borne les reprises internes, au lieu de l'effacer ; le total des reprises depuis la création de la sortie reste lu par `present.status` ; rien n'est retiré | `present.output_restarted` |
| `present.latency.read` | `output?`, `images?` (au plus `present.markers.records`), `cursor?` | enregistrements complets des marqueurs (§3.14) | `observe` | non | — |
| `present.latency.get` | `output?`, `window_ms?`, `by?` (`mode`, `kind`) | latence de l'entrée à l'affichage et erreur d'animation : p50, p90, p99, maximum ; part des heures estimées | `observe` | non | — |
| `present.latency.export` | `output?`, `path`, `format` (`csv`, `presentmon`) | chemin écrit, nombre d'images | `persist` (travail de fond) | **oui** sur un fichier qui existe : la version remplacée est gardée par `replace_files`, `undone_by = "backup.restore"` ; non sinon | `job.finished` |
| `present.milestone.add` | `name`, `output?`, `image?` (l'image en cours par défaut) | le jalon posé : son nom, l'image, l'heure ; refus nommé (`present.milestone_table_full`) ; au-delà de `present.milestones.per_image` pour une image, compté et dit | `control` (une écriture dans l'anneau des jalons ; aucune donnée du jeu changée) | non | — |
| `vendor_latency.status` | — | outils offerts par API et par carte, chemin pris, forcé ou bloqué et sa raison ; dernier rapport de l'outil, **dit comme sa propre mesure** | `observe` | non | — |
| `xr.status` | — | runtime (OpenXR, ou services de composition sous visionOS), état de la session (sous visionOS, aussi l'état de la couche : en pause, en marche, invalidée), vues, heure d'affichage prédite, raison d'un blocage (dont le refus de la carte, `gpu.path_blocked { capability: "xr_session" }`, tel qu'il est rendu), attentes du runtime comptées, reprises après `gpu.queue_busy` (`busy_retries`, `busy_lost`, la plus longue suite d'une image ; amendement 2, §3.17) | `observe` | non | — |
| `xr.session.create` | — | session ouverte, ou refus nommé : `xr.no_runtime` ; `xr.blocked` (module ou chemin bloqué ; sous visionOS, `reason: "compositor_layer_not_received"` tant que la couche n'est pas reçue, §3.17) ; ou **le refus de la carte tel quel**, `gpu.path_blocked { capability: "xr_session", reason }`, tant que la liste du verrou de la frontière de la carte ouverte n'est pas vide (`gpu.md` §3.20, point 6 ; une carte ne s'ouvre pas par la lecture d'une autre ; amendement 2) | `control` | non | `xr.session.created` |
| `xr.session.destroy` | — | session fermée | `control` | **oui**, marque `no_way_back` (DEC-270 ; `commandes.md` amendement 43 point 73) : la session du casque ne revient pas ; `xr.session.create` en ouvre une neuve ; sans accord de plus | `xr.session.destroyed` |

**Événements** : `window.created`, `window.destroyed`, `window.resized`, `window.moved`,
`window.mode_changed`, `window.visibility_changed`, `window.focus_changed`,
`window.occlusion_changed`, `window.display_changed`, `window.close_requested`,
`window.surface_revoked`, `window.surface_restored`, `window.surface_release_slow`,
`window.display.added`, `window.display.removed`, `window.display.changed`,
`input.device.added`, `input.device.removed`, `input.ring_overflowed` (regroupé, une fois par
`input.report_interval_ms` et par producteur, avec le compte ; `input` lit ses propres réglages,
puisqu'il vit sans `present` dans un hôte outil), `input.raw_registration_lost`,
`input.gamepad.path_changed` (amendement 12 : l'ancien et le nouveau chemin des manettes, la raison ;
au démarrage et à chaque changement), `input.pad_history_lost` (amendement 12 : regroupé comme
`input.ring_overflowed`, avec la manette et le compte),
`input.map.reloaded`, `input.map.refused`, `input.map.player_changed`, `input.situation_changed`,
`present.mode_changed`, `present.path_changed`, `present.hdr_changed`, `present.in_flight_changed`,
`present.output_failed` (la sortie, la cause, les reprises faites, la borne, et si une reprise suit),
`present.output_restarted` (la sortie, la cause de l'échec, le compte de reprises ; interne ou de dehors),
`present.images_missed` (regroupé, avec le compte et le plus grand retard), `present.wait_overrun`,
`vendor_latency.path_changed`, `xr.session.created`, `xr.session.destroyed`. L'événement de
changement de cadence est celui de `frame.md` (`frame.cadence_changed`).

**Ce qui n'est pas une commande, et pourquoi.** Échantillonner une frontière, lire le début d'une
image, présenter une image : ce sont des appels du moteur faits par ses nœuds et ses fils, pas des
actions d'un utilisateur ; leur état se lit par les commandes ci-dessus. La capture d'une image est
`gpu.surface.export` (`gpu.md` §9). Le rejeu d'une partie est celui des scripts de `commandes.md`.

**Les actions et états de la spec §16, et ce qui les porte ici** (EX-10) :

| Action ou état de la spec | Ici |
|---------------------------|-----|
| plafond d'images par seconde | réglage `present.cap_hz` (`setting.set`), effectif dans `present.status` |
| synchronisation verticale ; intervalle de synchronisation | réglage `present.mode` ; l'intervalle n'est pas exposé : il découle du mode et du pas entier m (`present.status`) |
| profondeur de synchronisation jeu, rendu, soumission | réglage `present.images_in_flight` (aucune valeur négative ni mélange de notions, spec §12) |
| mode de présentation Vulkan ; nombre d'images de DXGI | réglage `present.mode`, changé à chaud (sans recréer là où K3 est lue) ; le nombre d'images découle des images en vol |
| taux variable | réglage `present.vrr.mode` |
| marge de synchronisation (décalage d'image) | réglages `present.late_start.mode`, `present.late_start.margin_us` |
| lissage de cadence | aucun lissage de cadence : la cadence suit l'écran ; le plafond se règle |
| cadence fixe | `frame.clock_mode` et `frame.output.rate_hz` (`frame.md`) |
| cadence de test irrégulière, saccade forcée | `frame.md` (ses commandes d'essai) ; ici `input.event.simulate` et l'arrêt d'une image par `gpu.crash.simulate` (`gpu.md`) servent les essais |
| mode basse latence tiers | réglage `vendor_latency.mode` ; `vendor_latency.status` |
| indicateur de mesure | réglage `present.latency.flash` |
| lire la latence mesurée, le temps d'image, l'attente | `present.latency.read`, `present.latency.get`, `present.status` (sortie structurée) |
| lire le compteur de présentation, le temps de la soumission | `present.status`, `present.latency.read` |
| poser un jalon de latence à soi | `present.milestone.add` (et `ImageMarkers::milestone` depuis le code du jeu, §3.14) ; lu par `present.latency.read` |
| plafonnement de présentation iOS | réglage `present.cap_hz` et plage du lien d'affichage, comme sur macOS ; au-dessus de 60 Hz sur un iPhone à ProMotion, le paquet de l'application doit le permettre par sa clé de propriétés (`CADisableMinimumFrameDurationOnPhone`, non relue aujourd'hui, à écrire par l'empaquetage de P8) : jusque-là la plage lue le dit |
| réglages et état de la résolution dynamique | P3 (`niveaux-de-rendu.md`) |
| capture de trace | `profiling.*` (P0) ; `gpu.capture.export` |
| cadence cible de la plateforme | réglage `present.cap_hz` et pas entier m |
| injecter des événements d'entrée | `input.event.simulate` |
| événement de début et de fin d'image, d'échantillonnage | événements de `frame.md` ; abonnement par `event.subscribe` (`commandes.md`) ; la latence par `present.latency.read` |
| lissage de la souris | réglage `input.mouse.smoothing`, et la carte |
| souris à haute précision | réglage `input.mouse.path` ; `window.set { cursor: locked }` |
| chemin d'entrée de macOS, fil de souris brute de Windows | réglages `input.mouse.path`, `input.gamepad.path`, `input.gamepad.fallback` ; état par `input.gamepad.status` |
| mode inactif hors du premier plan | `frame.output.background_rate_hz` (`frame.md`) ; `present.occluded_policy` |
| sommeil de l'interface | `frame.output.redraw` (`frame.md`) |
| contexte de liaisons ; valeur d'une action | `input.situation.set` ; `input.command.list`, `input.state.get` |
| remapper une commande pour un joueur | `input.row.set`, `input.row.remove`, `input.row.clear`, `input.shape.set`, `input.element.wait` |
| montrer, cacher, réduire, agrandir, mettre au premier plan une fenêtre | `window.set { visible, minimized, maximized, focus, attention }` |
| état d'entrée courant | `input.state.get`, `input.device.get` |
| état de la présentation (mode, images, image perdue) | `present.status` |
| plein écran ou fenêtré | `window.set { mode }` |

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Portée `global` sauf mention ; sources « projet,
plateforme, utilisateur, session » sauf mention ; `writer = author` sauf mention. **Chaque défaut fixe
porte `machine = none`** (`reglages.md` §3.3) ; tout ce qui dépend de la machine (cadence d'écran,
précision mesurée, période) a un défaut dérivé d'un fait lu. « Périodes » veut dire la période
nominale de l'écran de la sortie, lue (§3.8) ; pour une sortie hors écran ou de casque, celle de sa
cadence (`frame.output.rate_hz`, ou celle du runtime). La colonne « par niveau de rendu » est vide : ce
design ne choisit aucune qualité d'image (le profil HDR suit l'écran, pas un niveau).
**Comptes, recomptés par script le 2026-11-29, à l'amendement 2** : 95 réglages (13 `window.*`,
32 `input.*`, 44 `present.*`, 2 `vendor_latency.*`, 4 `xr.*` ; le quatrième, `xr.busy_retry_margin_permille`, par l'amendement 2), 9 constantes, 38 commandes (9 `window.*`,
16 `input.*`, 9 `present.*`, 1 `vendor_latency.*`, 3 `xr.*`). **L'amendement 12 ajoute** 4 réglages
`input.*` (`input.gamepad.fallback`, `input.gameinput.runtime_source`,
`input.gameinput.dispatch_quota_us`, `input.gameinput.wake_threshold_permille`), 2 constantes, 1
commande `input.*` (`input.gamepad.status`) et 2 événements ; ce que l'amendement 8 change à ces
comptes est dit à son point 18.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `window.pump_class` | choix (classes de l'ordonnanceur) | `critical` ; `reasoning` : chaque événement est daté à sa réception sur ce fil | celles de l'ordonnanceur | — | global | rechargement (hôte) : la classe se pose à l'attache | — |
| `window.max` | entier | 16 ; `reasoning` : les fenêtres détachables de l'éditeur (T-EDI-6) et leurs aperçus | 1 à 256 | fenêtres | global | rechargement (module) | — |
| `window.request_capacity` | entier | 64 ; `reasoning` : les demandes de plusieurs fils entre deux tours de la boucle ; pleine, la commande rend `window.busy` (`retryable`) | 8 à 4 096 | demandes | global | rechargement (module) | — |
| `window.notice_capacity` | entier | 256 ; `reasoning` : un redimensionnement à la souris produit beaucoup d'avis ; plein, les avis de taille se regroupent (le dernier gagne) et se comptent | 16 à 65 536 | avis | global | rechargement (module) | — |
| `window.display.max` | entier | 16 ; `reasoning` : un mur d'écrans de production (T-PV) | 1 à 256 | écrans | global | rechargement (module) | — |
| `window.display.poll_ms` | entier | 2 000 ; `reasoning` : là où aucun avis du système n'est lu (Linux, Android, iOS), un écran branché **pendant qu'une sortie présente** est vu en deux secondes ; jamais au repos (§3.8) ; `to_measure` C-5 | 100 à 60 000 | ms | global | immédiat | — |
| `window.initial_mode` | choix `windowed`, `borderless`, `exclusive` | `windowed` ; `reasoning` : le choix du joueur, gardé | — | — | global ; `writer = player` | immédiat (fenêtre suivante) | — |
| `window.initial_size_permille` | entier | 750 ; `reasoning` : une fenêtre neuve laisse voir le bureau autour d'elle | 100 à 1 000 | ‰ de l'écran | global | immédiat | — |
| `window.close_policy` | choix `stop`, `notify` | règle : `stop` pour l'hôte « jeu », `notify` pour l'hôte « éditeur » (fait `host.kind`) | — | — | global | immédiat | — |
| `window.ime_default` | booléen | `false` ; `reasoning` : un jeu n'ouvre la saisie de texte que dans un champ (P3b) | — | — | global | immédiat | — |
| `window.surface_release_warn_ms` | entier | 250 ; `reasoning` : un quart de seconde ; au-delà, l'attente du fil principal ou du fil de présentation neuf sur la destruction de la surface est un défaut à corriger, et se dit (§3.7) ; le module `window` ne lit aucun réglage d'un autre module | 10 à 60 000 | ms | global | immédiat | — |
| `window.display.config_retries` | entier | 4 ; `reasoning` : une configuration des écrans qui change entre la requête de tailles et la requête elle-même est rare ; quatre essais de suite le couvrent sans boucle sans fin (PW22) ; au-delà, la cadence de winit est prise et dite | 1 à 64 | essais | global | immédiat | — |
| `window.display.read_retries` | entier | 4 ; `reasoning` : la liste des écrans s'écrit rarement ; une lecture qui la croise quatre fois de suite rend la liste précédente et se compte (§3.8) | 1 à 64 | relectures | global | immédiat | — |
| `input.max_event_rate_hz` | entier | 16 000 ; `reasoning` : deux souris à 8 000 Hz (S32) | 125 à 1 000 000 | Hz | global | rechargement (module) | — |
| `input.ring_span_ms` | entier | 250 ; `reasoning` : un pas ou une image figés un quart de seconde ne perdent aucun événement ; `to_measure` B6 | 10 à 10 000 | ms | global | rechargement (module) | — |
| `input.ring_records` | entier | règle : `input.max_event_rate_hz` × `input.ring_span_ms` ÷ 1 000, arrondi à la puissance de deux supérieure | 256 à 16 777 216 | enregistrements | global | rechargement (module) | — |
| `input.text_ring_bytes` | entier | 4 096 ; `reasoning` : plusieurs secondes de frappe rapide et une validation de méthode de saisie | 256 à 1 048 576 | octets | global | rechargement (module) | — |
| `input.raw_batch_bytes` | entier | 65 536 ; `reasoning` : un lot d'entrées brutes d'une souris à 8 000 Hz pendant plusieurs millisecondes de retard du fil (Windows) ; `to_measure` B6 | 4 096 à 16 777 216 | octets | global | rechargement (module) | — |
| `input.devices.max` | entier | 64 ; `reasoning` : quatre joueurs locaux, leurs appareils, et des périphériques adaptés | 4 à 4 096 | appareils | global | rechargement (module) | — |
| `input.touch.max_points` | entier | 16 ; `reasoning` : dix doigts, et la marge des tablettes | 1 à 256 | points | global | rechargement (module) | — |
| `input.os_timestamp` | choix `auto`, `reception` | `auto` : l'heure du système quand le chemin la donne | — | — | global | immédiat | — |
| `input.timestamp.max_skew_ms` | entier | 50 ; `reasoning` : au-delà, c'est un saut d'horloge et non un retard d'événement ; `to_measure` B6 | 1 à 10 000 | ms | global | immédiat | — |
| `input.mouse.path` | choix `auto`, `native`, `winit` | `auto` : le chemin natif là où il existe (§3.5) | — | — | global | rechargement (module) | — |
| `input.mouse.smoothing` | choix `off`, `shape` | `off` (EX-12) ; `shape` laisse le profil de source d'un joueur lisser, quand il le demande | — | — | global | immédiat | — |
| `input.gamepad.path` | choix `auto`, `native`, `xinput`, `gilrs`, `off` (amendement 12) | `auto` ; `reasoning` : le chemin natif de chaque plateforme (Windows : GameInput, DEC-268 ; macOS, iOS, iPadOS : GameController ; Linux : gilrs ; Android : les événements de manette du système, par winit et `android-activity`, §3.9, leur chemin exact lu par `fenetre-L2`), et, là où il manque, le repli selon `input.gamepad.fallback` (§3.5, §3.9) ; **sans fenêtre, `auto` vaut `off`** (raison `no_window_auto_off`) : un serveur dédié ne charge rien pour des manettes qu'il n'a pas (§3.19). `native` : le chemin natif seul ; là où il manque, les manettes sont bloquées et dites, quelle que soit `input.gamepad.fallback`. `xinput` (Windows) : force le repli (XInput, et gilrs pour les manettes que XInput ne voit pas), pour B6 et les essais ; **hors de Windows, il n'a pas de sens** : il est lu comme `auto` et le dit (raison `path_not_on_this_system`), sans refuser le réglage, pour qu'un même projet serve sur toutes les plateformes. `gilrs` : gilrs pour toutes. `off` : aucune manette, rien de chargé | — | — | global | rechargement (module) | — |
| `input.gamepad.fallback` (amendement 12) | choix `allow`, `block` | `allow` ; `reasoning` : un joueur dont la machine n'a pas GameInput joue quand même avec sa manette, avec l'écart du repli dit au §13.1, et le jeu le sait (`input.gamepad.status`, `input.gamepad.path_changed`) ; `block` sert un jeu qui préfère refuser la manette plutôt que d'en perdre un appui bref (rythme, compétition) | — | — | global | rechargement (module) | — |
| `input.gameinput.runtime_source` (amendement 12) | choix `auto`, `system`, `installed`, `beside_game` | `auto` ; `reasoning` : la règle du chargeur de Microsoft (GI4) : des trois moteurs d'exécution, le plus récent ; **et deux choix de ce design, pas de GI4** (§3.9) : à version égale, celui du jeu, puis l'installé, puis celui de Windows (la copie du jeu est celle avec laquelle il a été essayé) ; un candidat qui échoue (autre architecture, API v4 refusée, chargement en échec) laisse essayer le suivant, pour qu'une copie neuve et cassée ne cache pas un moteur plus ancien qui porte la v4 ; les autres valeurs n'en prennent qu'un, pour essayer le jeu avec et sans le redistribuable, comme Microsoft le recommande (GI4) ; une origine absente mène au repli ou au blocage, dit ; changé en marche, il ne vaut qu'au redémarrage si un moteur est déjà chargé (`runtime_fixed_for_process`) | — | — | global | rechargement (module) | — |
| `input.gameinput.dispatch_quota_us` (amendement 12) | entier | 500 ; `reasoning` : la part de temps visée par **une** tranche de `Dispatch` (GI12 : une cible, pas une borne ; au moins un élément par tranche) ; entre deux tranches, la boucle lit ses messages avec un délai nul, puis repasse sans attendre tant que `Dispatch` dit qu'il reste du travail (`Rearm::Again`, §3.9) : une demi-milliseconde est donc le plus long retard qu'une rafale de GameInput impose aux messages du fil (la souris à 8 000 Hz rapporte toutes les 125 µs ; son tampon d'entrées brutes, lu par lots, garde ce qui arrive pendant une tranche, M2) ; 0 fait une tranche d'un seul élément ; rien n'est perdu, seul l'ordre des tranches change ; `to_measure` B6 | 0 à 100 000 | µs | global | immédiat | — |
| `input.gameinput.wake_threshold_permille` (amendement 12 ; point 26) | entier | 0 ; `reasoning` : toute lecture réveille le fil de GameInput, qui la lit et la met dans la case, exacte ; le plancher des axes décide seul de l'événement, donc de l'image (§3.9) ; un seuil posé devient le seuil analogique du rappel (bloqué et dit si l'en-tête ne l'a pas) et fait lire les manettes aux visées tant que le jeu tourne ; **il n'est pas posé par défaut** parce que la référence à laquelle GameInput le compare n'est pas écrite : un retour au neutre par petits pas pourrait ne déclencher aucun rappel et laisser, au repos, une valeur fausse dans la case ; `to_measure` C-5, B6 (et la lecture de l'en-tête) | 0 à 1 000 | ‰ de la course d'un axe | global | rechargement (module) | — |
| `input.gamepad.axis_change_floor_permille` (amendement 12, points 14 et 26) | entier | 3 ; `reasoning` : **un plancher de réveil, pas de valeur** : la case de l'appareil prend toujours la valeur lue, exacte, et la frontière et l'image la lisent là ; le plancher décide seulement si un changement devient un événement de l'anneau, donc réveille le conducteur et fait dessiner ; une borne de la course (0, 1, −1) et le neutre (0) font toujours un événement ; 3 ‰ est sous le pas d'un axe codé sur un octet (une gâchette de XInput, 0 à 255 : 1/255 ≈ 3,9 ‰), pour qu'un pas réel en soit toujours un, et retient le bruit des axes plus fins ; plus de soixante fois sous la zone morte par défaut d'un moteur répandu (0,2, I2) ; ni lissage ni zone morte ; 0 fait un événement de toute lecture ; s'applique à **tout producteur de manettes, sur toutes les plateformes** (§3.9) ; `to_measure` C-5, B6 | 0 à 100 | ‰ de la course d'un axe | global | immédiat | — |
| `input.gameinput.stuck_handle_wakes` (amendement 12, point 11) | entier | 64 ; `reasoning` : le nombre de **passages de suite qui n'ont rien livré** (aucune lecture, aucun avis), qu'ils viennent d'un retour d'attente immédiat (poignée trouvée levée dès l'entrée dans l'attente) ou d'un `Rearm::Again` (un `Dispatch` qui dit « il reste du travail » sans rien livrer ; point 25), au-delà duquel la poignée du répartiteur est déclarée bloquée, pour la session, et GameInput lu aux visées (§3.9) ; un passage vide isolé est normal (du travail arrivé pendant la tranche précédente et déjà fait, du travail interne de GameInput) ; soixante-quatre de suite ne viennent que d'une poignée qui reste levée file vide ou d'un travail qui ne finit pas, et ne coûtent, estimés et non mesurés, que quelques dizaines de microsecondes avant la garde ; la boucle ne peut donc jamais tourner sans fin ; `to_measure` CI de Windows (`gameinput_handle_rearms_after_dispatch`) | 4 à 65 536 | retours d'attente | global | rechargement (module) | — |
| `input.pad.idle_wait_ms` | entier | 1 000 ; `reasoning` : la borne ne sert qu'à lire le jeton d'arrêt du fil de gilrs (gilrs n'offre pas d'attente qu'un autre fil interrompe, G1) : l'arrêt du module prend au plus une seconde, au prix d'un réveil par seconde au repos là où gilrs sert (Linux ; le repli de Windows ; table des réveils, §6) | 10 à 60 000 | ms | global | immédiat | — |
| `input.pad.rest_poll_ms` | entier | 16 ; `reasoning` : au repos, un appui sur une manette XInput est vu dans le temps d'une image à 60 Hz, ce qui suffit à réveiller le jeu ; seulement **dans le repli de Windows** (GameInput absent), tant qu'une manette XInput est branchée, et pour GameInput **seulement si sa poignée est déclarée bloquée** (§3.9, table des réveils, §6) ; `to_measure` C-5 | 1 à 1 000 | ms | global | immédiat | — |
| `input.pad.read_lead_us` | entier | règle : le retard p99 mesuré du réveil de `t3dd-input-raw` à l'échéance de sa lecture visée (XInput en repli, ou GameInput sous un seuil de réveil posé ou une poignée déclarée bloquée ; calibré au démarrage, puis glissant) ; jamais un nombre de machine (§3.9) | 0 à 100 000 | µs | global | immédiat | — |
| `input.report_interval_ms` | entier | 1 000 ; `reasoning` : un événement regroupé par seconde au plus, pour ne pas noyer les abonnés ; à `input`, qui vit sans `present` dans un hôte outil ; lu à partir du troisième temps d'`entrees-L1` (amendement 8 point 65) : d'ici là, l'écrire ne change rien | 100 à 60 000 | ms | global | immédiat | — |
| `input.read_retries` | entier | 4 ; `reasoning` : une lecture sous numéro de séquence qui croise quatre écritures de suite rend le relevé précédent : la lecture du début de l'image reste bornée même à 8 000 Hz (§3.9) ; `to_measure` B6 | 1 à 64 | relectures | global | immédiat | — |
| `input.element_wait_max_ms` | entier | 30 000 ; `reasoning` : un menu de remappage attend la touche du joueur au plus trente secondes, puis rend `timed_out` | 100 à 600 000 | ms | global | immédiat | — |
| `input.focus_loss.release` | booléen | `true` ; `reasoning` : aucune touche collée au retour (CL-14) | — | — | global | immédiat | — |
| `input.replay_mutes_devices` | booléen | `true` ; `reasoning` : un rejeu exact n'admet que les actions relevées | — | — | global | immédiat | — |
| `input.track` | texte (nom de piste) | règle : la piste d'autorité principale (`frame.md` §3.4) | 64 caractères | — | global | point de service | — |
| `input.map.file` | texte (chemin du projet) | `input/map` ; `reasoning` : un nom stable du projet | 1 024 caractères | — | global | rechargement (ressource `input_map`) | — |
| `input.map.player_rows` | liste bornée de textes (`SettingList<SettingText>`, `reglages.md` §3.3) : une ligne par élément, « commande emplacement situations élément geste », vérifiée par le module contre la carte ; adresse par profil (`@user:<profil>`) | vide : la carte du projet seule | la borne déclarée de la liste est la borne haute de `input.map.max_player_rows` ; au-delà de sa valeur courante, refus `input.map.player_rows_full` ; chaque ligne vérifiée contre la carte à l'écriture | — | **utilisateur** ; `writer = player` ; écrit par `input.row.*` | rechargement (ressource `input_map`), en fond, échange au point de service | — |
| `input.map.player_shapes` | liste bornée de textes (`SettingList<SettingText>`) : un profil par élément, « élément champs », vérifié par le module ; adresse par profil | vide : les profils de la carte du projet | sensibilité de 0,5 à 2 fois celle du projet au moins (XAG 107 : ±50 %) ; zones mortes de 0 à 1 | — | **utilisateur** ; `writer = player` ; écrit par `input.shape.set` | idem | — |
| `input.map.max_rows` | entier | 1 024 ; `reasoning` : un jeu complet compte quelques centaines de lignes, par commande, emplacement et situation | 16 à 65 536 | lignes | global | rechargement (ressource `input_map`) | — |
| `input.map.max_player_rows` | entier | 256 ; `reasoning` : un joueur peut remapper chaque commande d'un jeu complet, dans plusieurs situations | 0 à 65 536 | lignes | global | rechargement (ressource `input_map`) | — |
| `input.map.max_commands` | entier | règle : le nombre de commandes `play = input` déclarées par les modules du projet, lu au gel du registre (`commandes.md`) ; il dimensionne le tampon des valeurs tardives | 1 à 4 096 | commandes | global | rechargement (ressource `input_map`) | — |
| `input.map.max_pending_gestures` | entier | 32 ; `reasoning` : les gestes à durée en attente en même temps pour un joueur (appuis longs, doubles appuis), toutes les touches d'une main et leurs combinaisons ; au-delà, le geste se compte (`input.gesture_dropped`) | 1 à 4 096 | gestes | global | rechargement (ressource `input_map`) | — |
| `input.gesture.hold_ms` | entier | 500 ; `reasoning` : un appui long se distingue d'un appui ordinaire en une demi-seconde ; le joueur l'allonge ou le raccourcit pour son accessibilité (XAG 107) | 50 à 10 000 | ms | **utilisateur** ; `writer = player` | immédiat (frontière suivante) | — |
| `input.gesture.tap_ms` | entier | 200 ; `reasoning` : un appui bref est relâché en moins d'un cinquième de seconde | 20 à 5 000 | ms | **utilisateur** ; `writer = player` | immédiat | — |
| `input.gesture.double_gap_ms` | entier | 300 ; `reasoning` : deux appuis à moins de trois dixièmes de seconde font un double appui ; le joueur l'élargit pour son accessibilité | 50 à 5 000 | ms | **utilisateur** ; `writer = player` | immédiat | — |
| `input.inject.max_events` | entier | 256 ; `reasoning` : un appel d'agent ne remplit pas l'anneau d'un coup | 1 à 65 536 | événements | global | immédiat | — |
| `input.inject.time_window_ms` | entier | 10 000 ; `reasoning` : un rejeu envoie d'un appel une suite enregistrée de quelques secondes, datée sur l'horloge du moteur ; au-delà, c'est une faute d'unité ou l'horloge d'un autre processus, et un événement daté loin dans l'avenir retiendrait toutes les injections suivantes (amendement 8 point 79) | 1 à 60 000 | ms | global | immédiat (point de service suivant) | — |
| `input.inject.max_motion` | entier | 100 000 ; `reasoning` : un mouvement ou une molette d'un seul événement reste loin en dessous, même relevé sur une image d'une souris rapide ; à la borne haute, une file pleine de mouvements à cette borne (16 777 216 × 10⁶ unités) reste sous les 2⁴⁷ unités où la différence de deux sommes se replie (`MOTION_SUM_SCALE`) (amendement 8 point 82) | 1 à 1 000 000 | unités de l'appareil | global | immédiat (point de service suivant) | — |
| `present.mode` | choix `auto`, `fifo_paced`, `mailbox`, `fifo`, `immediate` | `auto` (DEC-158, §3.13) | — | — | global ; `writer = player` | immédiat (présentation suivante ; recréation hors de l'image si l'API l'exige) | — |
| `present.images_in_flight` | choix `auto`, `1`, `2` | `auto` (§3.12) | au plus `gpu.images_in_flight_capacity` − 1 | images | global ; `writer = player` | immédiat | — |
| `present.layer_images` | choix `auto`, `2`, `3` | `auto` : règle, k + 1 (2 avec une image en vol, 3 avec deux), posée par `configure` sur la couche ; `2` et `3` pour la mesure (le cas « garde contre sans garde » de `bench/pacing`, §12) ; Metal seulement : Apple n'admet que 2 ou 3 (A7) ; ailleurs sans effet, le nombre d'images découlant des images en vol (§3.12) | `2`, `3` | images | global | rechargement (ressource `surface`) | — |
| `present.in_flight.auto_budget_permille` | entier | 900 ; `reasoning` : la règle de DXGI (une image en vol quand le processeur et la carte font moins d'une image à eux deux, S4), moins un dixième de marge pour que la bascule ne se fasse pas au bord ; `to_measure` B1 | 100 à 1 000 | ‰ de la période | global | immédiat | — |
| `present.in_flight.hysteresis_ms` | entier | 500 ; `reasoning` : une durée, pour que la bascule ne change pas de sens plus de deux fois par seconde quelle que soit la cadence ; `to_measure` B1 | 10 à 60 000 | ms | global | immédiat | — |
| `present.cap_hz` | `Option<Rate>` | vide : aucun plafond | `1/1` à `4000/1` (la borne de `frame.md`) | Hz | global ; `writer = player` | immédiat | — |
| `present.vrr.mode` | choix `auto`, `on`, `off` | `auto` : allumée là où l'écran et l'API la portent | — | — | global ; `writer = player` | immédiat | — |
| `present.vrr.cap_margin_us` | entier | règle : le retard p99 mesuré des présentations sur leur heure visée, au moins `present.vrr.cap_margin_floor_permille` de la période | 0 à 100 000 | µs | global | immédiat | — |
| `present.vrr.cap_margin_floor_permille` | entier | 30 ; `reasoning` : quelques images par seconde sous le haut de la plage (S18, résumés), tant qu'aucune mesure n'est faite ; `to_measure` B4 | 0 à 500 | ‰ de la période | global | immédiat | — |
| `present.late_start.mode` | choix `auto`, `off` | `auto` (§3.12) | — | — | global | immédiat | — |
| `present.late_start.margin_us` | entier | règle : le retard p99 mesuré du réveil du fil de présentation sur `present.predict.window_ms`, calibré au démarrage puis glissant, moins ce que l'attente active retire ; jamais un nombre de machine ; si « départ − maintenant » est plus petit, l'image part au signal (§3.12) | 0 à 100 000 | µs | global | immédiat | — |
| `present.wait.calibration_samples` | entier | 64 ; `reasoning` : assez d'attentes hors de l'image, à la période de l'écran, pour un premier p99 avant la première image ; la fenêtre glissante prend ensuite le relais ; seul compte un retour à l'échéance ou après, jamais un retour avancé par un réveil (lien en pause pendant la calibration, §3.12) ; `to_measure` B5 | 8 à 4 096 | attentes | global | rechargement (ressource `present_thread`) | — |
| `present.deadline_guard_permille` | entier | 125 ; `reasoning` : là où l'API ne donne pas d'échéance de rendu, un huitième de la période pour le compositeur ; `to_measure` B1 | 0 à 1 000 | ‰ de la période | global | immédiat | — |
| `present.predict.window_ms` | entier | 1 000 ; `reasoning` : une seconde d'images ; `to_measure` B1 | 100 à 60 000 | ms | global | immédiat | — |
| `present.predict.quantile_permille` | entier | 990 ; `reasoning` : viser de manquer au plus une image sur cent ; `to_measure` B1 | 500 à 1 000 | ‰ | global | immédiat | — |
| `present.wait.method` | choix `auto`, `park`, `futex_deadline`, `high_res_timer` | règle : par système, `high_res_timer` sous Windows quand FW1 est écrite (B1), `park` sinon ; `futex_deadline` sous Linux et Android ; `park` sous Apple ; jamais de fil d'aide (aucun fil de plus que ceux de la table du §3.6) | celles écrites pour la plateforme | — | global | rechargement (ressource `present_thread`) | — |
| `present.wait.spin_margin_us` | entier | règle : le retard p99 mesuré du sommeil du fil de présentation, bornée par `present.wait.spin_budget_permille` | 0 à 10 000 | µs | global | immédiat | — |
| `present.wait.spin_budget_permille` | entier | 20 ; `reasoning` : au plus 2 % d'un cœur, la règle de Q-W1 (`frame.md` §3.5) | 0 à 1 000 | ‰ d'un cœur | global | immédiat | — |
| `present.thread_class` | choix (classes de l'ordonnanceur) | `critical` ; `reasoning` : son réveil est sur le chemin de l'image | celles de l'ordonnanceur | — | global | rechargement (ressource `present_thread`) | — |
| `present.signal_timeout_periods` | entier | 4 ; `reasoning` : un signal perdu se voit en quelques images, sans prendre un signal en retard pour un signal perdu ; `to_measure` B2 | 1 à 1 000 | périodes | global | immédiat | — |
| `present.signal_fallback_after` | entier | 8 ; `reasoning` : huit manques de suite, chacun après `present.signal_timeout_periods` périodes sans signal, ne sont plus un signal en retard mais un chemin perdu ; le passage au repli se dit ; `to_measure` B2 | 1 à 10 000 | manques de suite | global | immédiat | — |
| `present.output.failure_policy` | choix `restart`, `stay_failed` | `restart` ; `reasoning` : le choix du mainteneur pour la perte de la carte (DEC-241 : rouvrir et continuer, `gpu.lost.policy = reopen`), appliqué à une sortie dont le fil de présentation finit sur une erreur ou une panique ; même modèle que `gpu.lost.policy` (§3.7) | — | — | global ; `writer = player`, comme `gpu.lost.policy` | immédiat | — |
| `present.output.max_restarts` | entier | 3 ; `reasoning` : le défaut et les bornes de `gpu.lost.max_reopens` : au-delà, l'échec revient et la reprise ne sert plus ; compté par sortie et par session, remis à zéro par `present.output.restart` lancée de dehors, ou après `present.output.healthy_run_ms` de marche sans échec (§3.7) | 0 à 100 | reprises | global | immédiat | — |
| `present.output.healthy_run_ms` | entier | 60 000 ; `reasoning` : un échec qui revient dans la minute qui suit une reprise est la même panne qui boucle, et la borne doit l'arrêter ; un échec après une minute de marche saine est une panne neuve, et le compte repart de zéro (§3.7) | 1 000 à 86 400 000 | ms | global | immédiat | — |
| `present.acquire_timeout_periods` | entier | 2 ; `reasoning` : une acquisition n'attend jamais plus de deux images | 1 à 1 000 | périodes | global | immédiat | — |
| `present.present_wait_timeout_periods` | entier | 4 ; `reasoning` : la même borne que le signal de l'écran : une présentation N − k que rien ne confirme en quatre périodes est dite estimée, sans prendre un compositeur lent pour une surface occultée ; `to_measure` B2 | 1 à 1 000 | périodes | global | immédiat | — |
| `present.occluded_policy` | choix `pause`, `keep` | `pause` (D16) ; `keep` sert une capture d'une fenêtre cachée | — | — | global | immédiat | — |
| `present.late_latch.mode` | choix `auto`, `submit`, `gpu`, `off` | `auto` : `gpu` là où son lot a lu la règle, `submit` sinon (§3.11) | — | — | global | immédiat | — |
| `present.late_latch.set` | choix `camera`, `late_presented` | `camera` ; `reasoning` : le verrou avant la soumission coûte un appel par entité | — | — | global | immédiat | — |
| `present.reprojection.mode` | choix `off`, `rotation` | `off` (T-LAT-14) | — | — | global ; `writer = player` | rechargement (ressource `output_image`) : la marge de bord change la taille rendue | — |
| `present.reprojection.guard_band_permille` | entier | 40 ; `reasoning` : « quelques pour cent de la largeur » (étude, R5) ; `to_measure` B3 | 0 à 250 | ‰ de la largeur | global | rechargement (ressource `output_image`) | — |
| `present.hdr.profile` | choix `auto`, `sdr`, `extended_linear`, `hdr10_pq`, `hlg` | `auto` (§3.13) | — | — | global ; `writer = player` | rechargement (ressource `surface`) | — |
| `present.hdr.paper_white_nits` | `Option<f32>` | vide : la valeur du système si elle se lit, sinon 203 ; `standard:` BT.2408 (H1) ; l'écran de calibration de P3b l'écrit | 48 à 1 000 | cd/m² | **utilisateur** ; `writer = player` | immédiat | — |
| `present.markers.history_ms` | entier | 2 000 ; `reasoning` : deux secondes, ce qu'un profileur montre d'un coup d'œil | 100 à 600 000 | ms | global | rechargement (ressource `markers`) | — |
| `present.markers.records` | entier | règle : `present.markers.history_ms` × `display.max_refresh_hz`, à défaut la borne haute de `frame.output.rate_hz` ; jamais une cadence supposée | 8 à 1 048 576 | images | global | rechargement (ressource `markers`) | — |
| `present.latency.flash` | booléen | `false` ; `reasoning` : un carré dans l'image du jeu ne sert qu'au banc matériel ; le joueur ne doit jamais le voir sans l'avoir demandé | — | — | global | immédiat | — |
| `present.latency.flash_size_px` | entier | 32 ; `reasoning` : assez grand pour un capteur posé sur l'écran | 4 à 512 | pixels logiques | global | immédiat | — |
| `present.latency.flash_corner` | choix `top_left`, `top_right`, `bottom_left`, `bottom_right` | `top_left` ; `reasoning` : un coin où l'on pose un capteur sans cacher le jeu ; le banc matériel le choisit selon son écran | — | — | global | immédiat | — |
| `present.latency.flash_level_permille` | entier | 1 000 ; `reasoning` : le blanc entier donne au capteur le plus grand écart avec l'image | 1 à 1 000 | ‰ du blanc | global | immédiat | — |
| `present.choreographer.slots` | entier | 16 ; `reasoning` : un rappel du chorégraphe par image en attente au plus, et les rappels qu'un écran éteint ne tire plus ; table pleine : aucun rappel neuf, l'image part sur le minuteur de repli et se compte (§6) | 2 à 1 024 | cases | global | rechargement (ressource `present_thread`) | — |
| `present.milestones.max` | entier | 32 ; `reasoning` : les jalons nommés d'un jeu (prise de visée, tir, impact, son) et ceux d'un outil | 0 à 4 096 | noms | global | rechargement (ressource `markers`) | — |
| `present.milestones.per_image` | entier | 4 ; `reasoning` : les jalons posés pour une même image ; au-delà, compté (`present.milestone_dropped`) | 1 à 64 | jalons | global | rechargement (ressource `markers`) | — |
| `present.report_interval_ms` | entier | 1 000 ; `reasoning` : un événement regroupé par seconde au plus, pour ne pas noyer les abonnés | 100 à 60 000 | ms | global | immédiat | — |
| `present.path.force` | réglage à clé (clé : une capacité de la table des chemins ; valeur : un chemin de la ligne ou `off`) | vide : tout suit ce qui est lu | les clés et chemins du §3.5 ; une valeur inconnue est refusée par son nom | — | global | rechargement (module) | — |
| `vendor_latency.mode` | choix `auto`, `engine`, `reflex`, `anti_lag`, `xell`, `off` | `auto` : l'outil du fabricant quand le pilote l'offre (extensions de Vulkan) ou que sa bibliothèque, livrée avec le pilote, a sa licence lue (Direct3D 12), `engine` sinon (question 2 (a) du §13.4, DEC-251) | — | — | global ; `writer = player` | immédiat | — |
| `vendor_latency.boost` | booléen | `false` ; `reasoning` : la hausse des fréquences de la carte coûte de l'énergie, au choix du joueur | — | — | global ; `writer = player` | immédiat | — |
| `xr.form_factor` | choix `head_mounted`, `handheld` | `head_mounted` ; `reasoning` : le module `xr` sert d'abord un casque ; un appareil tenu à la main (téléphone) est le cas que l'auteur choisit | — | — | global | rechargement (module) | — |
| `xr.reprojection` | choix `runtime`, `rotation` | `runtime` : celle du runtime ; la nôtre, rotation seule, éteinte (T-XR-5) | — | — | global | immédiat | — |
| `xr.blend_mode` | choix `auto`, `opaque`, `additive`, `alpha_blend` | `auto` : `opaque` si le runtime l'annonce, sinon le premier qu'il annonce (T-XR-9) | les modes annoncés par le runtime | — | global | immédiat | — |
| `xr.busy_retry_margin_permille` | entier | 500 ; `reasoning` : la borne des reprises après `gpu.queue_busy` est l'échéance que le runtime donne pour l'image moins cette part de sa période d'affichage (§3.17) ; le jeton de la file n'est tenu que le temps d'un appel natif de soumission (`gpu.md`, invariant 6), si bien qu'une demi-période couvre des milliers de reprises et laisse au compositeur du runtime l'autre moitié, sa part avant l'affichage n'étant pas lue ; mesure attendue sur un casque (TM-P5, §13.2) ; amendement 2 | 0 à 1 000 | ‰ de la période d'affichage du runtime | global | immédiat (lu à chaque reprise) | — |

**Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage.**

| Constante | Valeur | Raison |
|-----------|--------|--------|
| forme d'un enregistrement d'entrée | 64 octets, champs du §3.9 | identifiant de format : la frontière, l'image et le relevé la lisent |
| forme d'un enregistrement de marqueurs | champs du §3.14 | identifiant de format : `present.latency.read` et l'export la lisent |
| nombre maximal d'images en vol | 2 | **décision** du mainteneur (T-LAT-2, DEC-158) : la borne haute de `present.images_in_flight` ; la changer est une décision, pas un réglage |
| les quatre genres de valeur d'une commande d'entrée | `press`, `scalar`, `planar`, `motion` | identifiants de format de la carte et des arguments des commandes d'entrée |
| `SITUATION_BITS`, le nombre de situations d'une carte | 64 | identifiant de format : les situations d'un joueur tiennent dans **un** mot, et une ligne sert par un seul test de masque (§3.10) ; plus de situations demanderait un autre format, pas un réglage |
| `MOTION_SUM_SCALE`, l'échelle des sommes monotones | 2⁻¹⁶ de l'unité de l'appareil | identifiant de format : la frontière et la lecture de l'image lisent les mêmes sommes à la même échelle ; sur 64 bits, elle laisse 2⁴⁷ unités d'appareil avant le tour, soit des années à 8 000 Hz |
| la liste des modes, des profils, des chemins | énumérations du §4 | identifiants |
| le nombre de cases de XInput | celui de l'API, tel que `rusty-xinput` l'expose ; jamais écrit par nous | **imposée par l'API** ; non relue aujourd'hui, lot `entrees-L4` |
| la période d'interrogation de gilrs sous Windows | 8 ms dans son source (G2, GI10) | celle de la bibliothèque, pas la nôtre : c'est pourquoi le chemin natif existe |
| la version de l'API de GameInput demandée (amendement 12) | v4 | **identifiant de format** : l'interface que décrivent nos liaisons ; une autre version demanderait d'autres liaisons, pas un réglage ; un moteur d'exécution qui ne la porte pas mène au repli (GI6) |
| la durée de l'historique de GameInput, et le nombre de ses rappels par processus | une demi-seconde par appareil (GI7) ; 64 rappels (GI8), dont ce design pose deux | **imposées par la bibliothèque**, pas les nôtres |

### Dans l'éditeur

Sans objet en P2 : le premier éditeur arrive en P3b (DEC-063), et la règle demande cette section à
partir de P3c. Ce qui viendra, pour mémoire : la vue des marqueurs de latence et du rythme par
fenêtre (P3b), l'éditeur de cartes d'entrées (P8) ; chacun n'appellera que les commandes ci-dessus.

## 10. Stack et dépendances

**Choix des bibliothèques, sur les trois critères de DEC-102.** Toutes les sources de cette section
ont été consultées le **2026-11-27** ; leurs adresses sont au §3.2 ou ci-dessous. La pile impose
winit 0.30 pour les fenêtres et gilrs 0.11 pour les manettes, et laisse « les entrées brutes
natives par OS si winit ne suffit pas » à trancher en P2 (`04-stack-imposee.md`) : ce paragraphe
le tranche.

| Besoin du moteur (et le chantier où il arrive) | winit 0.30.13 (imposée) | SDL3 par la crate `sdl3` (bibliothèque C) | nos couches natives par plateforme | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------------------|---------------------------------------------|------------------------------------|-----------------------------------------------|
| fenêtres et boucle sur toutes les plateformes (P2) | offert (Win32, X11, Wayland, AppKit, UIKit, Android, Web ; W2) | offert (non vérifié aujourd'hui) | à écrire, une frontière par plateforme | — |
| heure du système sur les événements (EX-3, C-7) | **absent** (W7 : brouillon non fusionné) | non vérifié (lecture de la documentation de SDL3 non faite aujourd'hui) | offert là où le système la donne | chemins natifs ciblés (entrées brutes de Windows, GameController d'Apple), et l'heure de réception sur un fil qui ne fait rien d'autre ailleurs (§3.9) |
| souris brute | offert (W6) | offert (non vérifié) | offert | — |
| manettes | absent | offert (non vérifié) | à écrire | gilrs (imposée), plus les chemins natifs interrogés |
| écrans : plage variable, HDR | absent | non vérifié | offert | lecture native sûre sous macOS (A1) ; par `gpu.md` ailleurs |
| sûreté de l'interface | Rust sûr | liaisons d'une bibliothèque C, enveloppe sûre à évaluer | frontières à écrire partout | — |
| construction | Rust seul | une bibliothèque C à construire ou à trouver sur le système | Rust seul | — |
| licence | Apache-2.0 (W1) | Zlib (non relue aujourd'hui) | — | — |
| ce que changer toucherait | `t3dd_platform` seule : le reste du moteur ne voit que nos types (`WindowId`, `WindowNotice`, `DisplayInfo`, `InputRecord`) | idem | idem | — |

**Retenue : winit**, la pile imposée, sûre, sans bibliothèque C ; ses deux manques (l'heure du
système, les manettes) se comblent par des chemins natifs ciblés et par gilrs. SDL3 n'est pas
mesurée ni vérifiée aujourd'hui : l'écarter n'est pas un écart à la pile, la prendre en serait un, et
demanderait des chiffres.

| Besoin du moteur | gilrs 0.11.2 (imposée) | chemins natifs (GameInput sous Windows, amendement 12 ; GameController ; XInput par `rusty-xinput` en repli) | Si cela manque |
|------------------|------------------------|--------------------------------------------|----------------|
| manettes de tout genre, base de correspondances | offert (Windows, Linux, macOS, Web ; Android : non vérifié) | GameInput : Xbox, et les manettes HID que ses correspondances lisent, dont PlayStation, Switch Pro, Steam (GI1, GI9) ; GameController : celles qu'Apple reconnaît ; XInput : manettes à ce protocole seulement | sous Windows, le repli (XInput, gilrs pour le reste) quand GameInput manque ; ailleurs gilrs, lancé seulement tant qu'il sert |
| âge de l'entrée | sous Windows, jusqu'à 8 ms de l'interrogation de son fil (G2, GI10) ; son chemin XInput, 10 ms (G3) | GameInput : chaque lecture datée par le système et lue à son arrivée (comme une touche) ; GameController à la réception sur le fil principal ; XInput, en repli, lu juste avant chaque frontière de pas et chaque départ d'image (au plus l de plus qu'une touche, l mesuré) | dans le repli, `auto` prend le plus jeune des deux chemins (§3.9) |
| appui bref | sous Windows, perdu sans compte sous 8 ms (GI10) | GameInput : jamais perdu (historique d'une demi-seconde parcouru, GI7) ; XInput : perdu, compté | — |
| fils | trois fils à lui (G2) ; réveils au repos sous Windows (8 ms, même sans manette, GI10) | aucun de plus : GameInput et XInput tombent sur `t3dd-input-raw`, qui existe déjà ; GameInput rend ses rappels à ce fil par son répartiteur (GI8) | — |
| heure | heure murale (G2) ; noyau sous Linux | GameInput : heure du système (GI7) ; GameController : réception, ou heure du système si la fiche la donne ; XInput : heure de la lecture | — |
| licence | Apache-2.0/MIT (G1) | GameInput : son moteur d'exécution sous la licence de redistribution de Microsoft (GI2), hors de `deny.toml` (ce n'est pas une crate) : question 9 du §13.4 ; ses liaisons écrites par nous sur `windows` (MIT OR Apache-2.0) | — |

**Retenue : gilrs comme chemin commun de Linux, et les chemins natifs là où ils retirent de l'âge ;
sous Windows, GameInput (DEC-268), XInput et gilrs restant le repli quand il manque.**
**Écart chiffré à la pile imposée** (`04-stack-imposee.md`, point 4) : winit 0.30.13 ne donne
l'heure du système sur **aucune** des plateformes de bureau (W7) ; gilrs ajoute jusqu'à **8 ms**
d'âge sous Windows (G2), à comparer à une période de 8,3 ms à 120 Hz ; c'est pourquoi gilrs n'est,
sous Windows, que le repli de GameInput (amendement 12). Ces chiffres viennent des sources, pas
d'une mesure : B6 mesure l'âge par chemin sur la machine de mesure, et sous Windows dès qu'une
machine existe.

**Licences, toute la chaîne, avec les options retenues** (relevées sur crates.io le 2026-11-27 pour
les crates nommées ; la résolution complète par `cargo deny` se fait au premier lot de chaque crate,
puisque ce design ne lance pas Cargo) :

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `winit` | 0.30.13 (la clé `0.30` du `Cargo.toml` racine ; la version exacte est fixée par le fichier de verrouillage au lot `fenetre-L1`, qui la relit) ; **pas pris sous tvOS ni visionOS**, où cette version n'a aucun chemin (W8 ; dépendance sous condition de la cible, amendement 2) | sans défaut ; `rwh_06`, `x11`, `wayland`, `wayland-dlopen` ; **pas** de décorations dessinées par le client (`wayland-csd-adwaita`), qui tirent une pile de rendu de texte : le cadre de repli de `smithay-client-toolkit` sert | Apache-2.0 (W1) | par cible (W2) : `android-activity` 0.6.1 (MIT OR Apache-2.0), `ndk` 0.9 (MIT OR Apache-2.0), `smithay-client-toolkit` 0.19 (MIT), `xkbcommon-dl` 0.4.2 (MIT), `calloop`, `wayland-client`, `wayland-protocols`, `wayland-backend`, `x11-dl` (MIT, d'après leurs fiches : non relues une à une aujourd'hui), `x11rb` (MIT OR Apache-2.0, idem), `objc2` 0.5, `objc2-app-kit` 0.2, `objc2-foundation` 0.2, `objc2-ui-kit` 0.2, `block2` 0.5 (MIT ; Zlib OR Apache-2.0 OR MIT, idem), `core-foundation` 0.9, `core-graphics` 0.23 (MIT OR Apache-2.0, idem), `windows-sys` 0.52 (MIT OR Apache-2.0), `rustix` 0.38, `smol_str`, `tracing`, `dpi`, `cursor-icon`, `unicode-segmentation`, `ahash`, `memmap2`, `percent-encoding`, `raw-window-handle` 0.6 (licences permissives d'après leurs fiches, non relues une à une) | admise sous réserve de `cargo deny` au lot `fenetre-L1` ; **deux copies** des liaisons d'Apple (0.5 pour winit, 0.6 pour le reste du dépôt) : un coût de compilation (D14), dit au §13.2 |
| `gilrs` | 0.11.2 (dans le cache de la machine, pas encore dans `Cargo.lock`, `P2-lots.md` ; sous Windows, le repli seulement, amendement 12) | défaut (le chemin Windows.Gaming.Input sous Windows) ; **pas** l'option `xinput` de `gilrs-core` (son fil interroge à 10 ms, G3) | Apache-2.0/MIT (G1) | `gilrs-core` 0.6.8 (Apache-2.0/MIT) ; `fnv`, `log`, `uuid`, `vec_map` ; macOS : `objc2-io-kit` 0.3.2, `objc2-core-foundation` 0.3.2 ; Linux : `inotify`, `libc`, `nix` 0.31, `libudev-sys` 0.1.4 (MIT) ; Windows : `windows` (≤ 0.62) | crates : admises sous réserve de `cargo deny` ; **la bibliothèque système `libudev` que lie `libudev-sys` sous Linux est sous LGPL** (bibliothèque du système, **liée au lancement** : le programme ne démarre pas sans elle, à la différence du chargeur de Vulkan, chargé à la demande ; d'après le rôle de `libudev-sys`, dont le script de construction n'est pas relu aujourd'hui, lot `entrees-L3` ; hors de `deny.toml`) : **question 5 du §13.4** |
| `objc2-app-kit` | 0.3.2 | `NSScreen` seulement (A1) | Zlib OR Apache-2.0 OR MIT | celle du dépôt (`objc2` 0.6.5, `objc2-foundation` 0.3.2, `ordonnanceur.md` §10) | admise |
| `objc2-game-controller` | 0.3.2 (frontière d'Apple) | `GCMouse`, `GCKeyboard`, `GCController` et leurs entrées, `block2` | Zlib OR Apache-2.0 OR MIT (même famille ; fiche non relue aujourd'hui) | `block2` 0.6.2 (MIT, `gpu.md` §10) | admise sous réserve de `cargo deny` |
| `rusty-xinput` | 1.3.0 (`t3dd_input`, sous Windows seulement ; **le repli** de GameInput, amendement 12 ; ni dans `Cargo.lock` ni dans le cache de la machine : son téléchargement est celui qu'`entrees-L4` prévoit déjà, `P2-lots.md`) | défaut | Zlib OR Apache-2.0 OR MIT (G4) | `winapi` 0.3 (MIT OR Apache-2.0, d'après sa fiche, non relue aujourd'hui) : une seconde liaison de Windows dans l'arbre, à côté de `windows` (temps de compilation, D14, non mesuré) | admise sous réserve de `cargo deny` et de la lecture de son source par `entrees-L4` (la façon dont elle charge la bibliothèque du système, contre une bibliothèque piégée ; les marques de sa poignée) ; si l'une ne tient pas, la lecture de XInput revient dans la frontière de Windows, avec son dossier |
| `windows` | 0.62.2 (frontière de Windows ; la clé du dépôt ; **déjà dans `Cargo.lock`**, avec `windows-core` 0.62.2 et `windows-interface` 0.59.3) | `Win32_UI_Input`, `Win32_UI_Input_KeyboardAndMouse`, `Win32_UI_WindowsAndMessaging` (dont l'avis d'arrivée des appareils), `Win32_Devices_Display`, `Win32_Graphics_Gdi`, `Win32_System_LibraryLoader`, `Win32_System_Threading`, `Win32_Foundation`, `Win32_UI_Accessibility`, `UI_ViewManagement` ; pour GameInput (amendement 12) : `Win32_Storage_FileSystem` (la version de fichier de chaque moteur d'exécution), `Win32_System_SystemInformation` (le dossier du système), et la macro qui déclare une interface COM (`windows::core::interface`, de `windows-interface` : qu'elle demande ou non une option de `windows`, `[à vérifier]` par le lot) ; **aucune option de plus ne tire une crate qui n'est pas déjà dans `Cargo.lock`** (`[à vérifier]` par `cargo deny` au lot) | MIT OR Apache-2.0 | celles de `gpu.md` §10 | admise |
| `ndk` | 0.9.0 (frontière d'Android ; aussi dans la chaîne de winit) | `looper` | MIT OR Apache-2.0 (d'après sa fiche, non relue aujourd'hui) | `ndk-sys` (MIT OR Apache-2.0, idem) | admise sous réserve de `cargo deny` |
| `openxr` | 0.22.0 (frontière OpenXR, module `xr` ; `t3dd_xr` en nomme aussi les types, sans option, pour passer l'instance et l'identifiant du système à `create_xr_session` de `gpu.md`, amendement 2) | `loaded` (chargement du chargeur OpenXR à l'exécution) ; aucune liaison graphique ici : elles sont prises par les crates-frontière de Vulkan et de Direct3D 12 de `gpu.md` (question 8 (a), DEC-251 ; écrites par son amendement 7, sous leur option `xr`, la même version sans ses options par défaut) | MIT OR Apache-2.0 (X1) | `openxr-sys`, `libloading` (ISC, `gpu.md` §10) | admise sous réserve de `cargo deny` |
| `raw-window-handle` | 0.6.2 | défaut | MIT OR Apache-2.0 OR Zlib | aucune | admise (déjà prise par `gpu.md`) |
| `rustix` | 1.1.6 (la clé du dépôt) | `thread`, `std`, `time` : le futex à échéance du fil de présentation sous Linux et Android | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | — | admise (déjà prise par `frame.md`) |
| bibliothèques des systèmes (AppKit, UIKit, GameController, QuartzCore, user32, xinput, dcomp, libandroid, libwayland, libX11, libxkbcommon, libudev, le chargeur OpenXR) | celles du système | — | licences des systèmes, non liées statiquement | — | hors de `deny.toml` ; `libudev` (LGPL, liée au lancement par gilrs sous Linux) **admise comme une bibliothèque du système** (question 5 (a) du §13.4, DEC-251 ; DEC-061 vise les crates livrées), dite au rapport de P2 |
| le moteur d'exécution de GameInput (Windows ; amendement 12, DEC-268) | celui de la machine du joueur (Windows, ou le redistribuable installé), ou la copie livrée à côté du jeu : `GameInputRedist.dll` et `GameInputRawInputProxy.exe` du paquet NuGet `Microsoft.GameInput` 4.1.315 (GI1, GI4), **jamais lié** : chargé par son nom à l'exécution | — | **licence de redistribution de Microsoft** (GI2), propriétaire : ni MIT ni Apache ; hors de `deny.toml`, qui ne voit que les crates | — | **question 9 du §13.4, tranchée le 2026-11-30 (DEC-273)** : la licence est admise pour ces deux fichiers seulement, livrés à côté de chaque jeu Windows par l'export de P8, la licence jointe et l'auteur prévenu, un réglage du projet pour les retirer (§13.6) ; le moteur ne compile rien de Microsoft |
| l'en-tête C++ de GameInput et son chargeur statique (Windows), tels que le paquet les livre | ceux du même paquet | — | **MIT** depuis 3.5 (GI1 ; la mention dans l'en-tête même est `[à vérifier]` au téléchargement) | — | **lus, jamais compilés ni livrés** : l'en-tête donne l'ordre des méthodes de chaque interface et ses identifiants, que la frontière décrit en Rust (avec la mention MIT dans la crate, si l'en-tête la porte) ; le chargeur n'est pas lié, sa règle est refaite en Rust (§11) ; **le paquet est à télécharger : question 10 du §13.4** |

Aucune dépendance sous GPL, MPL ou CDLA dans les crates ; GameInput n'ajoute **aucune crate**
(amendement 12). Le poids à la compilation des crates
neuves (winit et sa chaîne, gilrs, `objc2-game-controller`, `openxr`) n'est **pas mesuré** ici :
le premier lot qui tire chacune publie son temps (`cargo build --timings`) et sa part dans la mesure
« crate feuille » de C-1.

### Frontières non Rust

Parler au système de fenêtres, aux entrées et au rythme de l'écran, c'est appeler du code qui n'est
pas du Rust. Ce design n'en écrit qu'**à quatre endroits**, et seulement là où aucune bibliothèque
sûre ne fait le travail : tout le reste passe par winit, gilrs, `rusty-xinput` (G4), `objc2-app-kit`
(fonctions marquées sûres, A1), les projections WinRT de `windows` (sûres) et les frontières de
`gpu.md`. Les trois
écrits de DEC-083 suivent ; le design **propose**, l'agent qui conduit le chantier inscrit s'il le
juge, dossier fait (DEC-086).

**Ce qui a été cherché, le 2026-11-27** (requêtes sans nom de projet) : « winit event timestamp OS
timestamp » ; « gilrs-core macos thread CFRunLoop IOHIDManager source » ; « Rust crate safe wrapper
Windows raw input GetRawInputBuffer » ; « CAMetalDisplayLink preferredFrameLatency
targetPresentationTimestamp » ; « Microsoft GameInput PC NuGet redistributable license » ; après la
conformité : « rusty-xinput crate XInputGetState safe wrapper docs.rs » (et les fiches de
`rusty-xinput`, de `gilrs-core` et de son chemin XInput), la fiche `NSNotificationCenter`
d'`objc2-foundation`, les pages de Microsoft sur les fenêtres de messages et `WM_DISPLAYCHANGE` ;
puis lecture des fiches crates.io et docs.rs des pistes, des sources de `gilrs-core`, et de la
documentation d'Apple, de Microsoft, d'Android et de Khronos du §3.2. **Le 2026-11-30, pour
GameInput (amendement 12, DEC-268)** (requêtes sans nom de projet) : « Microsoft.GameInput NuGet
package version redistributable » ; « GameInput Rust crate bindings gameinput-rs crates.io » ;
l'API de crates.io sur les noms `gameinput`, `game-input`, `gameinput-sys`, `gameinput-rs`,
`windows-gameinput`, `microsoft-gameinput`, `game_input`, `gameinput-bindings` et la recherche
« gameinput » ; le source de `windows` 0.62.2 et de `gilrs-core` 0.6.8 dans le cache de la machine ;
la documentation de Microsoft (GI1 à GI9).

| Piste sans `unsafe` à notre charge | Source (consultée le 2026-11-27) | Ce qu'elle fait | Pourquoi elle ne convient pas |
|------------------------------------|----------------------------------|-----------------|-------------------------------|
| winit seul | W1 à W7 | fenêtres, événements, souris brute, sûr | aucune heure du système (W7) ; pas de manettes ; sous Windows, il inscrit lui-même les entrées brutes non tamponnées sur le fil de sa fenêtre (une seule fenêtre par classe, M1) |
| gilrs seul | G1, G2 | manettes, sûr | jusqu'à 8 ms d'âge sous Windows, trois fils à lui, heure murale (G2) ; aucune souris ni clavier |
| `multiinput` 0.1.0, `wita`/`witas`, `raw-input` 0.0.1-alpha.2, `winsafe_input_manager` 0.1.0 (entrées brutes de Windows) | https://docs.rs/crate/multiinput/0.1.0 ; https://docs.rs/crate/witas/latest/source/src/raw_input.rs ; https://docs.rs/raw-input/latest/raw_input/all.html ; https://docs.rs/crate/winsafe_input_manager/latest/source/src/ | lectures d'entrées brutes, ou une bibliothèque de fenêtres qui les porte | `multiinput` date de 2020 (édition 2015) ; `raw-input` est une version alpha, documentée à environ un cinquième ; aucune n'est établie pour la lecture **tamponnée** (M2) ; `witas` est une bibliothèque de fenêtres entière, à côté de winit, pas une lecture ; `winsafe_input_manager` n'est pas une lecture d'entrées brutes |
| **XInput** : `rusty-xinput` 1.3.0 | G4 | lecture de XInput derrière une interface sûre, la bibliothèque chargée à l'exécution | **retenue** : FW3 sort de la frontière ; sous réserve de la lecture de son source par `entrees-L4` (chargement de la bibliothèque, marques de sa poignée) |
| XInput par l'option `xinput` de `gilrs-core` | G3 | XInput derrière gilrs | son fil interroge toutes les 10 ms et sonde les cases vides chaque seconde (G3) : l'âge et les réveils au repos que ce design retire |
| XInput par les liaisons de `windows` | https://microsoft.github.io/windows-docs-rs/ | l'appel du système | une fonction non sûre (pointeur d'état) : une frontière à nous, alors qu'une crate sûre existe |
| `thindx-xinput` | https://docs.rs/crate/thindx-xinput/latest/source/src/dll/imports.rs | liaisons de XInput | une version de prépublication datée (0.0.0-2024-02-04) : non retenue pour une dépendance |
| `objc2-game-controller` 0.3.2 seule | A2 | les types de GameController | les gestionnaires et les lectures de boutons y sont **non sûrs** (A2) : il faut une frontière, petite |
| `objc2-foundation` 0.3.2, `NSNotificationCenter` (écrans, accessibilité de macOS) | https://docs.rs/objc2-foundation/latest/objc2_foundation/struct.NSNotificationCenter.html | les observateurs de notifications | les deux façons d'ajouter un observateur y sont **non sûres** (`addObserver_selector_name_object`, `addObserverForName_object_queue_usingBlock`) : FA4, dans la frontière d'Apple |
| `objc2-quartz-core`, lien d'affichage | A4 | création, délégué, pause sûrs | sa pose sur une boucle est non sûre (A4) et il vit avec la couche de la surface : il est dans la frontière Metal de `gpu.md` (§3.20, `display_link`), pas dans une frontière de ce design |
| `ndk` 0.9.0 | https://docs.rs/ndk/latest/ndk/ | boucle `Looper` du NDK, fenêtre native | **aucun module du chorégraphe** dans la liste de ses modules : il faut une frontière pour lui |
| `std::thread::sleep`, `park_timeout`, `spin_sleep`, `wait_on_address` (attente précise sous Windows) | le dossier de `frame.md` §10 (2026-11-18) | sommeil précis ou réveillable, pas les deux | repris tel quel : la frontière de Windows porte le minuteur réveillable **seulement si** B1 sous Windows montre que le repli sûr ne tient pas son seuil (DEC-086) |
| projections WinRT de `windows` (`UISettings`, Windows.Gaming.Input) | https://microsoft.github.io/windows-docs-rs/ | sûres en Rust | gardées hors frontière : la taille de texte vient de là ; Windows.Gaming.Input reste à gilrs, dans le repli ; **pour les manettes, il ne remplace pas GameInput** : il ne donne que la lecture courante, sans historique ni avis de lecture (gilrs l'interroge donc toutes les 8 ms, GI10) : l'âge et la perte d'un appui bref que DEC-268 retire |
| **GameInput** : une crate qui l'enveloppe (amendement 12) | GI11 | — | **aucune n'existe** sur crates.io (GI11) |
| GameInput par les liaisons de `windows` | GI11 (source de `windows` 0.62.2) | — | **absent** de `windows` 0.62.2 : ni type ni fonction de GameInput |
| GameInput par gilrs | G1, GI10 | — | gilrs ne lit pas GameInput (Windows.Gaming.Input ou XInput seulement) |
| GameInput par SDL3 (qui a un lecteur GameInput) | I4 | une bibliothèque C, avec ses liaisons | la bibliothèque C à construire, écartée au §11 (SDL3) ; ses liaisons Rust appellent du C, donc de l'`unsafe` quelque part de toute façon |
| lier le chargeur `gameinput.lib` (MIT) au lieu de refaire sa règle | GI4, GI6 | le choix du moteur d'exécution, tel que Microsoft l'écrit | une bibliothèque statique C++ et sa bibliothèque d'exécution dans chaque construction Windows, téléchargée à la construction ; sa règle tient en une fonction, refaite dans la frontière (§11) ; et l'appel resterait non sûr |
| lire les manettes HID par les entrées brutes (option (1) de la question du mainteneur) | amendement 10 point 3 | — | non retenue par le mainteneur (DEC-268) ; elle demandait aussi de l'`unsafe` dans la frontière (les fonctions HID de Windows) |
| `openxr` 0.22.0 | X1 | « en grande partie sûre » | la création de la session est non sûre (X1) |
| écrire nos propres couches de fenêtres sur chaque système | — | — | des milliers de lignes de frontière là où winit est sûr et imposé ; rien ne le justifie |

**Conclusion : quatre crates-frontière minces, sans logique du moteur.** Leur surface et l'audit de
chaque appel natif sont en annexe de ce paragraphe.

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| `t3dd_win32_bridge` (Windows) | user32, dcomp, l'API d'attente du noyau, par `windows` 0.62 ; **GameInput** (amendement 12), son moteur d'exécution chargé à l'exécution, ses interfaces décrites dans la crate d'après l'en-tête (MIT) | 2026-11-27 : winit, gilrs, `multiinput`, `wita`/`witas`, `raw-input`, `winsafe_input_manager` ; pour XInput, `rusty-xinput` (retenue, hors frontière), `gilrs-core` et `thindx-xinput` (écartées) ; le dossier de l'attente de `frame.md` §10 (2026-11-18) ; **2026-11-30, pour GameInput** : crates.io, `windows` 0.62.2, gilrs, Windows.Gaming.Input, SDL3, le chargeur de Microsoft (GI11, GI10, ci-dessus) (adresses ci-dessus) | lecture tamponnée des entrées brutes sur un fil à nous, sa fenêtre cachée qui reçoit les avis des écrans, de l'accessibilité et des appareils, horloge du compositeur chargée à l'exécution, cadences exactes des écrans, réglages d'accessibilité, minuteur réveillable : aucune bibliothèque sûre ne les donne ; **GameInput** : aucune crate ne l'enveloppe, `windows` ne le décrit pas ; ses interfaces sont des tables de fonctions d'une bibliothèque chargée à l'exécution, appelées par des pointeurs : non sûr par nature. **Mis dans cette crate, et non dans une cinquième** : GameInput est lu sur le fil de FW2, dont la boucle attend la poignée de son répartiteur ; dans une autre crate, cette poignée, un objet natif, devrait sortir d'une frontière pour entrer dans l'autre | FW1, FW2, FW4, FW5, FW6, **FW7, FW8** ; FW9 écrite pour P7 (FW3 retirée : XInput par `rusty-xinput`) |
| `t3dd_apple_bridge` (macOS, iOS, iPadOS ; tvOS et visionOS, chaque message sous la condition des systèmes qui l'ont, PA12, amendement 2) | GameController, par `objc2-game-controller` ; les observateurs de notifications, par `objc2-foundation` | 2026-11-27 : `objc2-game-controller` (A2), winit (W6), `objc2-foundation` (`NSNotificationCenter`) | gestionnaires et observateurs non sûrs dans les seules liaisons existantes | FA1 à FA4 |
| `t3dd_android_bridge` (Android) | le chorégraphe de libandroid, chargé à l'exécution | 2026-11-27 : `ndk` 0.9.0 | aucun module du chorégraphe | FN1 à FN3 |
| `t3dd_openxr_bridge` (module `xr`) | le chargeur OpenXR, par `openxr` 0.22.0 : le chargeur, l'instance, l'attente d'image (amendement 2 : le début et la fin d'une image passent par `XrFrameGate` de `gpu.md`, appelé par `t3dd_xr`) | 2026-11-27 : `openxr` (X1) | chargement du chargeur ; la création de session, non sûre, et la chaîne d'images passent aux crates-frontière de Vulkan et de Direct3D 12 de `gpu.md` (question 8 (a), DEC-251) | FX1, FX2, FX4 |

**Ce que chaque frontière garantit** (chaque invariant dit **ce qui le tient**) :

1. **Les poignées du système ont une seule fin.** Chaque objet du système (minuteur, événement,
   fenêtre cachée, classe de fenêtre, inscription aux avis d'appareils, bibliothèque chargée, observateur, gestionnaire posé,
   boucle d'Android ; et, pour GameInput, amendement 12 : son interface, son répartiteur et la
   poignée d'attente de celui-ci, chaque appareil et chaque lecture tenus, un compte de référence
   rendu une fois) est **possédé** par un objet de la frontière, et fermé par sa destruction ; **la
   bibliothèque de GameInput est la seule exception : elle n'est jamais déchargée avant la fin du
   processus** (amendement 12, point 12) : que plus aucun fil de son moteur d'exécution n'exécute
   son code après la dernière interface rendue n'est écrit nulle part (GI12 ; PW47, `non vérifiée`),
   et décharger une bibliothèque dont un fil exécute encore le code serait un comportement indéfini
   atteint depuis une fonction sûre (la destruction de la session) ; la session ne rend donc jamais
   son chargement, une réouverture recharge le même fichier par le même chemin (le système ne fait
   qu'en augmenter le compte) et le premier moteur chargé reste celui du processus (FW7) ;
   quand un autre fil doit le toucher (réveiller une attente, arrêter une boucle), il passe par une
   **possession partagée** de cet objet, et la poignée n'est fermée qu'au dernier porteur : un
   réveil ne vise jamais une poignée fermée, ni réemployée par le système pour un autre objet.
   **Tenu par** : la possession (types).
2. **Le fil de chaque appel.** Ce qui doit tourner sur le fil qui pompe ses messages (la fenêtre
   cachée de Windows), sur le fil principal (GameController, les observateurs de notifications, avec
   le marqueur du fil principal de `objc2`), ou sur un fil qui a un `Looper` du NDK (le chorégraphe) est porté
   par un type **qui n'est pas `Send`**, créé sur ce fil. **Ce qui passe d'un fil à l'autre** (les
   réveilleurs et les arrêts : `HighResWaker`, `RawStop`, `LooperStop`, `VsyncRequest`) n'est `Send`
   ou `Sync` que si la crate enveloppée le dit d'elle-même, ou par une **marque posée à la main qui a
   sa ligne d'audit** (PW26, PW27, PN8) ; **aucun objet d'OpenXR ne passe d'un fil à l'autre** : tous
   sont créés sur `t3dd-xr-frame` et n'en sortent pas (PX7, amendement 2). Les marques suivent
   `gpu.md` P171 à P179. **Tenu par** : le type, et ces lignes.
3. **Aucun rappel ne survit à ce qu'il nomme.** Un gestionnaire ou un rappel donné au système nomme
   un état de la frontière ; cet état vit tant qu'un rappel peut venir : gestionnaires retirés avant
   l'appareil, observateurs retirés à l'arrêt, rappel du chorégraphe attendu jusqu'à son tir avant
   la fin de la boucle (il n'a pas d'annulation, D1) ; les deux rappels de GameInput retirés sur le
   fil qui les exécute (le répartiteur les y fait tomber, GI8), avant que leur état soit lâché. **Tenu par** : la frontière (ordre de l'arrêt),
   et la possession.
4. **Aucun rappel ne panique à travers le système.** Les rappels (`extern "system"` de la fenêtre
   cachée et de GameInput, blocs de GameController et des observateurs, rappels C du chorégraphe) ne font qu'écrire un enregistrement
   de taille fixe dans un anneau, ou une marque dans une table fixe (GameInput) ; ils n'ont aucun chemin de panique (pas d'indexation non vérifiée,
   pas d'arithmétique non contrôlée, pas d'emprunt qui échoue) : un anneau plein se compte. **Tenu
   par** : la frontière (revue et essai sous fautes injectées).
5. **Les tailles et les bornes.** Chaque tampon passé au système a sa taille connue de la frontière
   (lot d'entrées brutes, configuration des écrans, structure d'accessibilité, avis d'appareil),
   les indices (index d'une chronologie) sont comparés à la borne que l'API donne avant l'appel.
   **Tenu par** : la frontière, par des comparaisons toujours actives.
6. **Aucune fonction absente n'est appelée.** Ce qui dépend d'une version du système (horloge du
   compositeur, chorégraphe à chronologies, le moteur d'exécution de GameInput et la version de
   son API) se charge par son nom à l'exécution ; absent, la capacité est **bloquée et dite**,
   jamais appelée (pour GameInput : le repli, ou les manettes bloquées). **Tenu par** : la frontière (pointeur de
   fonction vérifié non nul, signature écrite d'après la fiche).

**Les entrelacements de deux fils essayés** (chaque ligne déroulée dans les deux ordres) :

| Fil 1 contre fil 2 | Pourquoi c'est sûr | Tenu par | Essai |
|--------------------|--------------------|----------|-------|
| réveil du minuteur (fil qui sert une commande) contre destruction du minuteur (fin du fil de présentation) | le réveilleur tient une possession partagée des deux poignées : elles ne se ferment qu'au dernier porteur | invariant 1 | `high_res_wait_wake_after_owner_drop` |
| arrêt des entrées brutes (fil du module) contre fin de la boucle de messages | l'arrêt pose un événement que la boucle attend avec ses messages ; l'événement est possédé en partage ; aucun message n'est posté à une fenêtre qui pourrait être détruite | invariants 1, 2 | `raw_input_stop_races_loop_exit` |
| inscription des entrées brutes par la frontière contre réinscription par winit | une seule fenêtre par classe (M1) : la dernière inscription gagne ; la frontière la relit à chaque changement d'appareil et se réinscrit, et le compte | contrôle toujours actif | `raw_registration_recovers_after_takeover` |
| rappel de GameController contre arrêt du module | les deux sur le fil principal (file principale) : jamais en même temps ; l'arrêt retire les gestionnaires avant de lâcher les appareils | invariants 2, 3 | `gc_handlers_cleared_before_release` |
| débranchement d'une manette d'Apple contre son gestionnaire | l'avis de débranchement et les gestionnaires tombent sur la même file sérielle | invariant 2 | `gc_disconnect_during_input` |
| rappel du chorégraphe en attente contre fin de sa boucle | l'état que nomme un rappel vit dans une case d'une table de la frontière qui dure tout le processus, réservée à sa création ; la boucle attend le tir du rappel en attente au plus `present.signal_timeout_periods` périodes, puis finit **sans rendre la case**, qui n'est reprise qu'une fois le rappel tiré (un écran éteint peut ne plus en donner : la case reste prise, et se compte) ; le rappel de cadence est retiré avant | invariant 3 | `choreographer_exit_waits_pending_callback`, `choreographer_slot_kept_until_fired` |
| réveil de la boucle d'Android contre sa fin | le `Looper` est retenu par le réveilleur jusqu'au dernier porteur | invariant 1 | `looper_wake_after_exit` |
| avis d'arrivée d'un appareil (fenêtre cachée) contre arrêt des entrées brutes | les deux sur `t3dd-input-raw` : l'arrêt désinscrit les avis avant de détruire la fenêtre, sur le fil de la boucle (PW25) | invariants 1, 2 | `device_notice_unregistered_before_window_destroyed` |
| notification d'écran ou d'accessibilité (macOS) contre arrêt de `window` | les deux sur le fil principal ; l'arrêt retire les observateurs avant de lâcher l'état qu'ils nomment (PA10) | invariants 2, 3 | `screen_watch_removed_before_release` |
| appel d'une fonction chargée contre déchargement de sa bibliothèque | la bibliothèque n'est déchargée qu'à la destruction de l'objet qui porte le pointeur, et aucun appel ne se fait sans emprunter cet objet | invariant 1 (possession) | `loaded_function_outlives_no_call` |
| rappel de GameInput contre arrêt (amendement 12) | les deux sur `t3dd-input-raw` : le répartiteur n'exécute un rappel que pendant une tranche de notre `Dispatch`, sur ce fil (en v4, même les premiers avis d'appareils, GI12) ; l'arrêt retire les rappels sur ce même fil, hors d'une tranche, donc sans rappel en cours ni attente (GI12 : depuis le fil du répartiteur, le retrait n'attend pas), puis lâche leur état | invariants 2, 3 | `gameinput_callbacks_removed_before_their_state` |
| rappel d'appareils contre son inscription (amendement 12, point 16) | en v4, les appareils déjà branchés arrivent par la file de travail, après l'inscription (GI12) ; et l'état du rappel est épinglé **avant** l'inscription : un avis qui tomberait pendant l'appel, sur ce même fil, trouverait un état valide | invariant 3 ; PW48 | `gameinput_device_callback_state_pinned_before_registration` |
| poignée du répartiteur contre travail restant (amendement 12, point 11) | une tranche qui laisse du travail rend `Again` : la boucle repasse sans attendre la poignée ; une tranche qui vide la file rend `Wait` ; une poignée restée levée file vide, ou un `Dispatch` qui dit « il reste du travail » sans rien livrer, est vu (passages de suite qui n'ont rien livré, qu'ils viennent d'un retour immédiat ou d'un `Again` ; point 25) et la poignée déclarée bloquée, pour la session, au-delà de `input.gameinput.stuck_handle_wakes`, GameInput étant alors lu aux visées : aucune manette figée, aucun relâché perdu, aucune boucle sans fin, quelle que soit la façon dont la poignée se réarme | PW46 ; contrôle toujours actif | `gameinput_work_left_is_resumed_without_wait`, `gameinput_stuck_handle_falls_back_to_aims`, `gameinput_handle_rearms_after_dispatch` (CI de Windows, vrai moteur) |
| départ d'une manette (rappel d'appareils) contre le parcours de ses lectures | les deux sur `t3dd-input-raw`, l'un après l'autre : le départ marque la case, le parcours qui suit lit les lectures restantes de l'historique (une lecture d'un appareil parti rend une erreur, GI7, qui finit le parcours), puis écrit les relâchés et rend l'appareil et sa dernière lecture | invariants 1, 2 | `gameinput_departure_during_walk_releases_once` |
| interface, lecture ou fil de GameInput encore vivant contre déchargement de son moteur d'exécution | **la bibliothèque n'est jamais déchargée avant la fin du processus** (invariant 1, PW47) : la session rend, dans l'ordre du §6, rappels, lectures, appareils, poignée, répartiteur et interface, mais jamais le chargement ; aucune de ces valeurs ne sort de la session (types non `Send`, aucun accès public) ; un fil du moteur d'exécution qui survivrait à la dernière interface trouve donc toujours son code | invariant 1 | `gameinput_runtime_stays_loaded_after_the_session`, `gameinput_reopens_the_same_runtime` |

**Toute manière dont un appelant en Rust sûr pourrait provoquer un appel natif invalide, et ce qui
la refuse** (la règle du projet : aucune fonction sûre d'une crate-frontière ne permet un
comportement indéfini ; « toujours actif » veut dire dans un jeu livré compris ; rien n'est mesuré) :

| Classe | Ce qui refuse | Toujours actif ? | Coût sur le chemin d'une image | Essais |
|--------|---------------|:----------------:|--------------------------------|--------|
| **la vie d'une poignée** (minuteur, événement, fenêtre cachée, inscription aux avis, bibliothèque, observateur, boucle) | possession ; possession partagée pour les réveilleurs (invariant 1) | oui | rien | ceux des entrelacements |
| **le fil** | types non `Send` créés sur leur fil ; marqueur du fil principal d'Apple (invariant 2) | oui | rien | essais de compilation `raw_input_thread_is_not_send`, `gc_watch_is_not_send`, `screen_watch_is_not_send`, `choreographer_loop_is_not_send`, `gameinput_session_is_not_send` (amendement 12) |
| **un type passé d'un fil à l'autre** (réveilleurs, arrêts ; aucun objet d'OpenXR, créés et gardés sur `t3dd-xr-frame`, PX7, amendement 2) | `Send` ou `Sync` de la crate enveloppée, ou marque posée à la main **avec sa ligne d'audit** (PW26, PW27, PN8) ; le lot lit la règle du système avant de poser la marque ; si elle ne la permet pas, la marque n'est pas posée, le type reste sur son fil, et ce qu'on y perd (un arrêt qui n'arrive qu'avec le processus) est un écart dit | oui | rien | `wakers_are_send_and_sync` (essai de compilation), `waker_used_after_owner_drop` |
| **un rappel qui survit à son état** | ordre de l'arrêt (invariant 3) | oui | rien | `gc_handlers_cleared_before_release`, `choreographer_exit_waits_pending_callback` |
| **une panique à travers le système** | rappels sans chemin de panique (invariant 4) | oui | rien | `callbacks_never_panic_under_full_ring` |
| **les bornes** (index de chronologie, tailles de tampons) | comparaisons avant l'appel (invariant 5) | oui | par rappel du chorégraphe : une comparaison par chronologie lue | `timeline_index_is_bounded`, `undersized_buffer_is_refused` |
| **une fonction absente du système** | chargement par nom, pointeur vérifié, capacité bloquée (invariant 6) | oui | rien (le pointeur est lu une fois) | `missing_compositor_clock_is_blocked` (Windows 10 simulé), `missing_vsync_callback_is_blocked` |
| **une valeur que l'API contraint** (échéance du minuteur, taille d'une structure, drapeaux d'inscription) | la valeur ne vient pas de l'appelant : la frontière la calcule (échéance relative saturée, `cbSize`, drapeaux fixés) | oui | une soustraction saturée par attente | `deadline_in_past_wakes_now`, `constrained_values_come_from_the_boundary` |
| **une interface de GameInput d'une autre version, ou décrite fausse** (amendement 12) | l'identifiant de l'interface v4 demandé à `GameInputInitialize`, qui refuse une version qu'il ne porte pas (GI6) ; l'ordre des méthodes et les identifiants recopiés de l'en-tête de la version épinglée du paquet, relus par la conformité ligne à ligne ; un essai sur la CI de Windows qui appelle chaque méthode employée sur le vrai moteur d'exécution | oui | rien (une fois, au chargement) | `gameinput_refuses_an_older_api`, `gameinput_every_used_method_answers` (CI de Windows, moteur présent ; sinon sauté et dit) |
| **une bibliothèque de GameInput prise au mauvais endroit, ou d'une autre architecture** (amendement 12) | chargement par chemin complet, dans les trois dossiers de la règle (GI4) seulement ; l'architecture refusée par le système (`0x800700D8`, GI4) mène au candidat suivant, puis, s'il n'en reste aucun, au repli | oui | rien | `gameinput_loader_searches_only_known_dirs`, `gameinput_wrong_machine_falls_back`, `gameinput_failed_candidate_tries_the_next` |
| **la création d'une session de casque** | **passée à `gpu.md`** (question 8 (a), DEC-251) et **écrite par son amendement 7** : ses crates-frontière de Vulkan et de Direct3D 12 créent la session (F33) et tiennent ses exigences (l'ancien PX2, PX3), dans leur audit ; sa frontière Metal tient la voie du casque d'Apple (F34) ; chacune refuse par `gpu.path_blocked { capability: "xr_session" }` tant que la liste du verrou de sa carte n'est pas vide (`gpu.md` §3.20, point 6) ; sous visionOS, la couche reçue reste dans la frontière Metal (§3.17, amendement 2) | — | — | l'essai `xr_session_refused_until_audited` est à `gpu.md`, Metal compris (§12) |
| **l'heure d'un événement d'Apple** | **non vérifiée** : la base de temps de l'heure de GameController ; d'ici sa lecture, l'heure de réception est prise (§3.9) | — | — | `gc_stamp_falls_back_to_reception` |

**Règles de la frontière** (`07-conventions-rust.md`) : une opération par bloc `unsafe`, un
commentaire `// SAFETY:` qui dit l'invariant ; une table de lints propre, identique à celle du
workspace sauf `unsafe_code` ; essais sous les sanitiseurs de la plateforme quand l'outil le permet ;
aucune logique du moteur ; aucune crate du moteur n'est employée. `t3dd_platform`, `t3dd_input`,
`t3dd_present`, `t3dd_vendor_latency` et `t3dd_xr` restent **en Rust sûr**.

**Les bibliothèques tierces qui contiennent de l'`unsafe`** : winit (maintenue par
l'organisation `rust-windowing`, un groupe de l'écosystème, pas l'équipe du langage ; usage large) ;
gilrs et `gilrs-core` (usage large ; son source a été lu pour ses fils, G2, G3) ; `rusty-xinput`
(un auteur, dernière version de 2023 ; son source est lu par `entrees-L4` avant d'être pris) ;
le moteur d'exécution de GameInput (Microsoft ; binaire, ni lié ni lu : seule sa documentation et
son en-tête le décrivent, amendement 12) ;
`objc2` et ses crates (générées depuis les en-têtes d'Apple, sûreté annotée méthode par méthode) ;
`windows` (Microsoft, générée depuis les métadonnées de Windows) ; `ndk`, `android-activity`
(maintenues par l'organisation `rust-mobile`, un groupe de l'écosystème) ; `smithay-client-toolkit`,
`wayland-*`, `x11rb`, `x11-dl` (bibliothèques de Wayland et X11 en Rust, d'usage large) ; `openxr`
(liaisons générées depuis le registre de Khronos). Leur confiance tient à leur génération depuis la
source officielle, à leur usage large, ou, pour `rusty-xinput`, à la lecture de son source par son
lot ; aucune n'est tenue pour sûre parce qu'un groupe la maintient.

### Annexe du §10 : la surface des crates-frontière, et l'audit de chaque appel natif (dossier DEC-086)

**La surface est dérivée du design, puis arrêtée.** Rien d'autre n'est public dans une
crate-frontière ; une fonction nouvelle n'y entre qu'avec sa ligne dans la table de recoupement et
ses lignes dans l'audit. Les appels au système faits **hors** des frontières, par des bibliothèques
sûres, sont listés aussi, pour que chaque verbe adressé au système dans le corps du design ait sa
ligne.

**Les fonctions.** 15 fonctions : 5 pour Windows (FW1, FW2, FW4, FW5, FW6 ; FW3 est retirée,
XInput passant par `rusty-xinput`, sûr), 4 pour Apple (FA1 à FA4), 3 pour Android (FN1 à FN3),
3 pour OpenXR (FX1, FX2, FX4 ; FX3 et FX5 sont retirées, la session et la chaîne d'images passant
aux crates-frontière de `gpu.md`, question 8 (a), DEC-251, amendement 1). **L'amendement 12 en
ajoute trois pour Windows** (GameInput, DEC-268) : FW7 et FW8, codées par `entrees-gameinput` ; FW9
(les vibrations), écrite ici et codée en P7 avec la commande du retour de force : **18 fonctions**,
dont 16 codées en P2 d'office, FW1 seulement si B1 sous Windows la demande, et FW9 en P7.

| # | Fonction sûre de la frontière | Ce qu'elle fait |
|---|-------------------------------|-----------------|
| FW1 | `HighResWait::new()`, `wait_until(deadline)`, `waker() -> HighResWaker` (`wake()`) | minuteur à haute résolution et événement attendus ensemble ; réveillable ; **pris seulement si B1 sous Windows le demande** (dossier de `frame.md` §10) |
| FW2 | `RawInputLoop::run(sink, stop, due: &mut dyn FnMut(Nanos) -> Option<Nanos>, extra: Option<&mut dyn LoopSource>)`, `RawStop::stop()`, `registration_ok() -> bool` ; `LoopSource`, un trait **scellé** (seule la crate en fait : sa poignée est d'un type dont seule la crate a le constructeur), écrit par `win32-pont-L1` avec une source d'essai ; `signaled` rend `Rearm` (`Wait`, `Again` ou `StopWaitingHandle`, amendement 12 point 11 ; une poignée qu'on n'attend plus ne l'est plus pour la session) | sur le fil appelant (`t3dd-input-raw`) : attend ses messages, son arrêt et, quand `extra` est donnée (amendement 12 : GameInput, par `GameInputSession::source(&mut self, sink: &mut dyn PadSink, quota_us: u64)`), sa poignée, **ensemble**, avec un délai qui tombe à l'échéance que rend `due` (la lecture visée suivante, de XInput en repli ou de GameInput sous un seuil de réveil non nul ou une poignée bloquée, faite par `due` lui-même, en Rust sûr, hors de la frontière ; `None` : aucun délai), délai calculé par la frontière, saturé ; la poignée signalée, il appelle la source (pour GameInput, FW8) ; **la source rend `Again`** (il reste du travail en file) : l'attente suivante a un délai nul (messages et arrêt lus, jamais bloquée) et la source est rappelée même sans signal ; **`Wait`** : l'attente reprend normalement ; la boucle dit à la source si sa poignée était déjà levée à l'entrée dans l'attente (une attente à délai nul sur la seule poignée la précède, **seulement juste après un passage de la source** qui a rendu `Wait` : une fois par passage de GameInput, jamais pour un message de la souris ; `signaled(immediate)`) ; la source peut aussi demander que sa poignée ne soit plus attendue (poignée déclarée bloquée, §3.9), la boucle ne gardant alors que messages, arrêt et `due` ; initialise l'appartement WinRT du fil, crée une **fenêtre cachée de niveau supérieur**, inscrit la souris et le clavier aux entrées brutes, lit l'entrée courante puis le reste par lots (M2), s'inscrit aux avis d'arrivée des appareils de jeu, reçoit `WM_DISPLAYCHANGE` et `WM_SETTINGCHANGE` et les écrit comme avis ; désinscriptions et destruction à la fin |
| FW3 | — (retirée : XInput par `rusty-xinput`, hors frontière, §10) | — |
| FW4 | `CompositorClock::load() -> Result<CompositorClock, Blocked>`, `wait(timeout) -> ClockOutcome` | horloge du compositeur de Windows 11, chargée par son nom (M4) ; `Occluded` rendu quand l'écran est éteint |
| FW5 | `display_rates(retries) -> DisplayRates` | cadences exactes (numérateur, dénominateur) des écrans actifs, avec leur nom de périphérique pour les rattacher aux écrans de winit ; au plus `retries` essais si la configuration change entre deux requêtes |
| FW6 | `accessibility() -> AccessibilityRead` | mouvement réduit, haut contraste, lecteur d'écran actif (paramètres du système) ; la taille du texte vient de `UISettings`, sûr, hors frontière, lu sur le fil de FW2 |
| FW7 (amendement 12) | `GameInputSession::open(source: RuntimeSource, slots: u16, wake_threshold: f32, stuck_wakes: u32) -> Result<GameInputSession, PadRuntimeMissing>`, `runtime() -> RuntimeInfo`, sa destruction | sur `t3dd-input-raw` : cherche les moteurs d'exécution dans les trois dossiers de la règle (GI4), lit leur version de fichier, les essaie **dans l'ordre** (le plus récent d'abord ; à version égale, celui du jeu, l'installé, celui de Windows ; ou le seul que `source` force), chacun par son chemin complet, jusqu'au premier qui donne l'interface v4 (`GameInputInitialize`, GI6) ; **le premier moteur qui a servi reste celui du processus** (une donnée simple gardée pour le processus : son origine et sa version ; jamais une poignée ; un candidat chargé qui a échoué reste chargé et n'est plus jamais appelé, PW49) : une réouverture le reprend par le même chemin, et refuse un autre (`RuntimeFixedForProcess`) ; épingle l'état des rappels, prend le répartiteur et sa poignée, **puis** pose le rappel d'appareils et le rappel de lecture (manettes et contrôleurs ; le seuil, si l'en-tête l'a), réserve la table de `slots` cases ; `PadRuntimeMissing` dit pourquoi (`NoRuntime`, `ApiRefused`, `WrongMachine`, `LoadFailed(code)`, `RuntimeFixedForProcess`), avec la liste des candidats essayés ; la destruction défait tout dans l'ordre du §6, **sauf la bibliothèque, jamais déchargée** (invariant 1, PW47) ; `GameInputSession` n'est pas `Send` |
| FW8 (amendement 12) | `GameInputSession::drain(&mut self, sink: &mut dyn PadSink, quota_us: u64) -> DrainReport`, `GameInputSession::source<'a>(&'a mut self, sink: &'a mut dyn PadSink, quota_us: u64) -> PadLoopSource<'a>` (un type nommé, qui fait `LoopSource` ; `GameInputSession`, nommée `GameInputPads` avant la troisième conformité, renommée pour ne pas porter le nom de la table des états de `t3dd_input`) ; `PadSink { attached(slot, &PadInfo), reading(slot, at_us, &PadState), detached(slot), history_lost(slot, &PadState) }` | appelée par FW2, par la source, à la poignée signalée, à un `Again`, ou à une visée : **une** tranche de `Dispatch` (les rappels marquent les cases), puis, pour chaque case marquée, chaque lecture suivante de l'historique, passée à `sink` comme une simple valeur (heure en microsecondes de GameInput, boutons, gâchettes, manches) ; rend ce que `Dispatch` a dit du travail restant (`work_left`, d'où `Rearm::Again`), le compte des passages vides de suite (FW2 lui dit, par `signaled(immediate)`, si la poignée était déjà levée à l'entrée dans l'attente ; tout passage, qu'il vienne d'un tel retour ou d'un `Again`, qui ne livre ni lecture ni avis en est un, point 25 ; `handle_stuck` au-delà de `stuck_wakes` de suite, d'où la demande de ne plus attendre la poignée), et la paire d'horloges du réveil (l'heure courante de GameInput, puis l'horloge monotone) ; aucune valeur native ne sort |
| FW9 (amendement 12 ; codée en P7) | `GameInputSession::set_rumble(slot, motors: [f32; 4])` | sur `t3dd-input-raw` : applique l'état voulu des quatre moteurs, bornés de 0 à 1 (GI9) ; écrite ici pour que P7 n'ait pas à rouvrir l'audit ; **pas de code en P2** (pas de code mort) |
| FA1 | `GcWatch::start(mtm, sink) -> Result<GcWatch, GcError>` | observateurs de branchement de la souris, du clavier et des manettes, gestionnaires posés sur chaque appareil avec la file principale, chaque événement écrit par `sink` (heure de l'événement si la fiche la donne, sinon réception) |
| FA2 | destruction de `GcWatch` (sur le fil principal) | gestionnaires retirés, observateurs retirés, appareils lâchés, dans cet ordre |
| FA3 | `accessibility(mtm) -> AccessibilityRead` | réglages de l'espace de travail ; **si leur fiche les marque sûres, cette fonction quitte la frontière** pour `t3dd_platform` (lot `apple-pont-L1`) |
| FA4 | `ScreenWatch::start(mtm, sink) -> Result<ScreenWatch, GcError>`, sa destruction | sur le fil principal : observe le changement des écrans (A5) et celui des options d'affichage de l'accessibilité, et écrit un avis par `sink` ; retire ses observateurs à sa destruction |
| FN1 | `ChoreographerLoop::run(sink, stop, slots)` | sur le fil appelant (`t3dd-android-vsync`) : `Looper` du NDK, chorégraphe, rappel de cadence (API 30), rappels d'image à chronologies (API 33) ou d'image (API 29), chargés par leur nom ; table de `slots` cases pour l'état des rappels |
| FN2 | `LooperStop::stop()` | réveille la boucle et lui demande de finir (après le rappel en attente) |
| FN3 | `VsyncRequest::request()`, `set_paused(bool)` | depuis un autre fil : demande le rappel suivant (posé par la boucle elle-même), ou met en pause |
| FX1 | `XrRuntime::load() -> Result<XrRuntime, XrError>` | chargement du chargeur OpenXR |
| FX2 | `create_instance(app, extensions) -> Result<XrInstance, XrError>`, `XrInstance::instance(&self) -> &openxr::Instance`, `XrInstance::system(&self) -> openxr::SystemId` | instance OpenXR 1.1 ; l'extension de liaison : sous Vulkan, `XR_KHR_vulkan_enable` quand le runtime l'offre, sinon `XR_KHR_vulkan_enable2` ; sous Direct3D 12, `XR_KHR_D3D12_enable` (amendement 2, `gpu.md` §3.20 point 2) ; l'instance se prête à `create_xr_session` de `gpu.md` |
| FX3 | — (retirée : la création de la session et sa liaison graphique passent aux crates-frontière de Vulkan et de Direct3D 12 de `gpu.md`, question 8 (a), DEC-251, amendement 1) | — |
| FX4 | `FrameLoop::new(waiter: openxr::FrameWaiter)`, `wait() -> XrFrameTiming`, `blend_modes(&XrInstance)` | l'attente d'image du runtime (l'heure d'affichage prédite, la période prédite, l'image à dessiner ou non), les modes de mélange annoncés ; elle reçoit de `gpu.md` l'attente telle quelle (`XrSessionParts::waiter`), **pas le flot** : le début et la fin d'une image passent par `XrFrameGate`, et les vues se situent par l'enveloppe `XrSession`, tous deux de `gpu.md`, appelés par `t3dd_xr` (amendement 2 ; une crate-frontière n'emploie aucune crate du moteur) |
| FX5 | — (retirée : la chaîne d'images du runtime, faite d'objets natifs de la carte, passe à `gpu.md`, qui la tient derrière `SurfaceTarget::Runtime` ; question 8 (a), DEC-251) | — |

**La table de recoupement : chaque section du design, ce qu'elle demande au système, et ce qui le
porte.** Je l'ai refaite en relisant le design section par section après la conformité, lots du
§14 compris.

| Section | Ce qu'elle demande au système | Ce qui le porte |
|---------|-------------------------------|-----------------|
| §3.6 fils | attacher le fil principal ; créer les fils dédiés | `ordonnanceur.md` (sûr) |
| §3.6, §3.7 | créer la boucle, créer, régler, détruire une fenêtre, la montrer, la cacher, la réduire, l'agrandir, demander le focus ou l'attention, réveiller la boucle, lire ses poignées | winit (sûr) ; `raw-window-handle` (sûr) |
| §3.6 | sous Apple, les appels de la couche (création, vue fille sous AppKit, taille, échelle, lien d'affichage, destruction) sur la surface prêtée | `gpu.md` F21 avec `MainThreadToken` (sûr pour nous ; P154, P155) |
| §3.6 | sous Apple, les réglages du lien (pause, reprise, latence, plage) sans prêt de la surface ; le réveil du fil de présentation par le délégué du lien et la lecture de ses heures | `gpu.md` F21 : `DisplayLinkControl` (amendement 3, ligne 1), `DisplayLinkSink` et `link_update` (amendement 4, ligne 1) ; le délégué et ses marqueurs sont à `gpu.md` (P156, P186 à P189), aucun ici |
| §3.7 | fenêtre retirée et rendue par le système (Android) ; entrée en arrière-plan (iOS) ; sortie de la boucle sous iOS | winit (sûr : `suspended`, `resumed`, `Occluded`, `exiting`) |
| §3.8 | lister les écrans, leur échelle, leur cadence en millihertz, leurs modes | winit (sûr) |
| §3.8 | intervalles de cadence, marges EDR (macOS) | `objc2-app-kit`, `NSScreen` (sûr, A1) |
| §3.8 | cadences exactes (Windows), essais bornés | FW5 |
| §3.8 | avis de changement des écrans (Windows) | FW2 (`WM_DISPLAYCHANGE` à la fenêtre cachée) |
| §3.8 | avis de changement des écrans (macOS) | FA4 |
| §3.8 | luminances de la sortie (Windows), espaces de la chaîne (Vulkan) | `gpu.md` §3.20 (demandes 3, 4 acceptées) |
| §3.9 | événements de clavier, souris, molette, toucher, texte ; souris brute ; focus ; verrou et recentrage du curseur | winit (sûr) |
| §3.9 | entrées brutes tamponnées (Windows) ; arrêt de leur fil ; vérifier l'inscription ; avis d'arrivée d'un appareil de jeu | FW2 |
| §3.9 | souris, clavier, manettes d'Apple et leurs branchements | FA1, FA2 |
| §3.9 | manettes par gilrs | gilrs (sûr) |
| §3.9 | manettes d'Android | winit et `android-activity` (sûrs) ; leur chemin exact n'est pas lu (lot `fenetre-L2`) |
| §3.9, §3.10 | (repli) lire une manette XInput ; les cases vides à l'avis d'arrivée | `rusty-xinput` (sûr, G4 ; source lu par `entrees-L4`) |
| §3.9, §3.10 (amendement 12) | charger GameInput, son répartiteur, ses rappels ; attendre sa poignée ; lire chaque lecture et chaque avis d'appareil | FW7, FW8, FW2 |
| §3.9 (amendement 12 ; P7) | les vibrations d'une manette par GameInput | FW9 |
| §3.9 | demander à winit de ne plus écouter les événements d'appareil | winit (sûr) |
| §3.12 | attente précise du fil de présentation (Linux, Android ; Apple) | `rustix` (sûr) ; `park` (sûr) |
| §3.12 | attente précise (Windows) | FW1 (si B1) ; sinon `park` (sûr) |
| §3.12 | signal de rythme : lien d'affichage, objet d'attente, attente et heures de présentation, chaîne de composition | `gpu.md` F21 (amendement 1, lignes 11 à 14 ; amendement 4, lignes 1 et 2 pour le lien : son réveil, ses heures, le refus de l'heure visée) |
| §3.12 | signal de rythme : horloge du compositeur (Windows 11 en fenêtré) | FW4 |
| §3.12 | signal de rythme : chorégraphe (Android) ; mise en pause | FN1, FN2, FN3 |
| §3.13 | acquérir, présenter, recréer, lire les heures et les comptes | `gpu.md` F21 (sûr pour nous) |
| §3.13 | occultation sous Windows (horloge du compositeur) | FW4 |
| §3.14 | jalons du jeu | aucun appel au système (écritures atomiques) |
| §3.15 | marqueurs, sommeil et mode des outils des fabricants | `gpu.md` F31 (amendement 1, ligne 15) |
| §3.17 | runtime, instance, attente d'image, modes de mélange ; la session, son début et sa fin d'image, ses vues situées et les images du runtime sont à `gpu.md` (F33, question 8 (a), amendement 7) ; sous visionOS, la couche, sa boucle, ses textures et la pose de l'appareil sont à `gpu.md` (F34, et la demande du §13.6) ; la scène qui donne la couche n'est pas établie (§3.17) | FX1, FX2, FX4 ; `gpu.md` F33, F34 (sûrs pour nous) |
| §3.18 | réglages d'accessibilité (Windows), relus sur `WM_SETTINGCHANGE` | FW6, FW2 |
| §3.18 | taille du texte (Windows) | `UISettings` de `windows` (sûr), lu sur `t3dd-input-raw`, dont FW2 a initialisé l'appartement WinRT (PW28) |
| §3.18 | réglages d'accessibilité (macOS), relus sur leur notification | FA3, FA4 |
| §3.18 | accessibilité d'iOS ; zones sûres (iOS, Mac à encoche, Android) | `objc2-ui-kit`, `objc2-app-kit`, `android-activity` : sûreté non lue (lot `fenetre-L2`) ; une lecture non sûre devient une fonction neuve de la frontière d'Apple, avec ses lignes ici, avant d'être écrite |
| §3.18 | curseur : visibilité, confinement, verrou, forme | winit (sûr) |
| §3.5 (`[pen]`, `[text]`, `[accessibility]`), §13.1 | stylet (messages de pointeur de Windows, événements de tablette d'AppKit, crayon d'UIKit, axes de pression d'evdev, genre d'outil d'Android) ; saisie de texte d'iOS et d'Android ; accessibilité de Linux (portail du bureau) et d'Android | **portés par un lot de P3b** (`interface-de-jeu.md`, §13.6) ; **aucune fonction ici** : chacun aura sa fonction de frontière et ses lignes d'audit dans ce lot-là |
| §3.20 | les réalisations d'une console | le dépôt du constructeur, sous sa licence ; rien ici |
| §9 | `input.device.list` (noms des appareils bruts) ; `window.display.reread` | FW2 ; winit, FW5 |
| §12 | essais des frontières | toutes |
| §14 | lots des frontières | FW1, FW2, FW4 à FW6, FA1 à FA4, FN1 à FN3, FX1, FX2, FX4 selon le lot ; FW7, FW8 par `entrees-gameinput` (amendement 12) |

**La relecture de l'annexe contre la table de recoupement** (refaite le 2026-11-27 après la
conformité) : chaque fonction F du design a sa ligne ; chaque ligne F est employée par au moins une
section ; chaque ligne F a au moins une précondition ci-dessous.

**L'audit.** Une ligne par **précondition de l'appel natif** que fait la fonction, et une ligne par
**marque `Send` ou `Sync` posée à la main** (comme `gpu.md` P171 à P179). **La règle de
comptage** (celle de `gpu.md`, DEC-245) : une précondition dont la source n'a pas été lue **en
entier** (une page non relue, lue « par résumé » ou « non mot à mot ») compte comme **non
vérifiée**, avec le lot qui la lira et ce qui la refuse d'ici là ; elle n'est pas comptée tenue
parce que la frontière la tient par construction. **Statut** dit ce qui la tient : `type` (le
compilateur), `possession` (une valeur possédée ou partagée), `frontière` (la valeur ne vient pas de
l'appelant : la frontière la calcule), `contrôle` (vérifiée par la frontière, toujours active),
`non vérifiée`, `non tenue`. 50 préconditions : 26 pour Windows (PW1 à PW28, sans PW15 ni PW16,
qui partaient avec FW3), 12 pour Apple (PA1 à PA12 ; PA12 par l'amendement 2), 8 pour Android (PN1 à PN8), 4 pour OpenXR
(PX1, PX4, PX6, PX7 ; PX2, PX3 et PX5 sont retirées, numérotation gardée, avec FX3 et FX5) : 50.

| # | Fonction | Précondition de l'appel natif (source) | Statut | Valeur de | Écrit au corps |
|---|----------|-----------------------------------------|--------|-----------|----------------|
| PW1 | FW1 | le drapeau de haute résolution du minuteur n'existe que depuis Windows 10 1803 (dossier de `frame.md` §10, étude S33 par résumé : page non relue) | `non vérifiée` — FW1 n'est pas écrite avant que B1 la demande ; le lot la lit alors ; d'ici là, un refus de création rend `park` | frontière | §3.12 |
| PW2 | FW1 | les deux poignées restent valides pendant toute attente et tout réveil, et ne sont pas réemployées pour un autre objet (règle des poignées non relue mot à mot, lot `win32-pont-L1`) | `non vérifiée` — partagées entre le minuteur et ses réveilleurs, fermées au dernier porteur | frontière | invariant 1 |
| PW3 | FW1 | l'échéance du minuteur est relative, négative, en centaines de nanosecondes, sans débordement (non relue mot à mot, lot `win32-pont-L1`) | `non vérifiée` — calculée depuis l'échéance absolue, saturée ; une échéance passée réveille tout de suite | frontière | §3.12 |
| PW4 | FW1 | au plus le nombre maximal d'objets d'une attente multiple (non relue, lot `win32-pont-L1`) | `non vérifiée` — deux objets, fixés par la frontière | frontière | — |
| PW5 | FW2 | la procédure de fenêtre ne déroule jamais une panique à travers le système (règle du langage) | `frontière` : invariant 4 | — | invariant 4 |
| PW6 | FW2 | la fenêtre se crée et ses messages se pompent sur le même fil (non relue mot à mot, lot `win32-pont-L1`) | `non vérifiée` — `RawInputLoop` n'est pas `Send`, créé et lancé sur son fil | frontière | §3.6 |
| PW7 | FW2 | une seule fenêtre par classe d'appareil dans le processus, la dernière inscrite (M1, lue) | `contrôle` : winit mis à l'écoute nulle avant l'inscription ; relecture des inscriptions à chaque changement d'appareil, réinscription comptée | frontière | §3.9 |
| PW8 | FW2 | la réception en arrière-plan exige une fenêtre cible non nulle (fiche `RAWINPUTDEVICE`, non relue, lot `win32-pont-L1`) | `non vérifiée` — la fenêtre cachée est toujours la cible | frontière | §3.9 |
| PW9 | FW2 | le tampon de la lecture par lots est aligné et de la taille annoncée ; un premier appel sans tampon donne la taille minimale (fiche `GetRawInputBuffer`, par résumé de recherche) | `non vérifiée` — tampon réservé au départ, de `input.raw_batch_bytes`, aligné ; taille passée par la frontière | frontière | §3.9 |
| PW10 | FW2 | l'entrée courante se lit avant la lecture par lots (fiche `GetRawInputBuffer`, par résumé) | `non vérifiée` — ordre écrit dans la boucle | frontière | §3.9 |
| PW11 | FW2 | la poignée d'une entrée brute ne vaut que pendant le traitement de son message (non relue, lot `win32-pont-L1`) | `non vérifiée` — lue dans le traitement, jamais gardée | frontière | §3.9 |
| PW12 | FW2 | la lecture des informations d'un appareil demande d'abord sa taille (non relue mot à mot, lot `win32-pont-L1`) | `non vérifiée` — deux appels, tampon réservé, taille bornée par la frontière | frontière | §3.9 |
| PW13 | FW2 | l'arrêt depuis un autre fil ne vise jamais une fenêtre détruite ni réemployée | `possession` : l'arrêt pose un événement partagé que la boucle attend avec ses messages ; aucun message posté | frontière | entrelacements |
| PW14 | FW2 | la désinscription passe une fenêtre cible nulle (M1, lue : sinon la validation échoue) | `frontière` | frontière | §3.9 |
| PW17 | FW4 | la bibliothèque se charge depuis le dossier du système seulement, contre une bibliothèque piégée (non relue mot à mot, lot `win32-pont-L1`) | `non vérifiée` — drapeau de recherche dans le dossier du système | frontière | §3.12 |
| PW18 | FW4 | le pointeur de fonction est non nul et de la signature de la fiche (M4 ; signature non relue mot à mot, lot `win32-pont-L1`) | `non vérifiée` — nul : capacité bloquée ; aucun appel avant que le lot ait relu la signature | frontière | invariant 6 |
| PW19 | FW4 | Windows 11, build 22000 au moins (M4, lue) | `contrôle` : absent → bloqué, dit | frontière | §3.5 |
| PW20 | FW4 | la bibliothèque reste chargée tant que le pointeur peut être appelé | `possession` : déchargée à la destruction de `CompositorClock`, que chaque appel emprunte | frontière | entrelacements |
| PW21 | FW4 | l'appel sans objet à signaler (compte nul) est permis (Chromium l'appelle ainsi, d'après la recherche ; non relue dans la fiche, lot `win32-pont-L1`) | `non vérifiée` — l'appel ne part pas avant que le lot l'ait lue | — | §3.12 |
| PW22 | FW5 | les tailles des tampons de la configuration viennent de la requête de tailles, et l'appel se refait si la configuration change entre les deux (non relue mot à mot, lot `win32-pont-L1`) | `non vérifiée` — tailles lues, au plus `window.display.config_retries` essais, hors de l'image ; au-delà, la cadence de winit | frontière | §3.8 |
| PW23 | FW6 | la structure du haut contraste porte sa taille (non relue mot à mot, lot `win32-pont-L1`) | `non vérifiée` — taille posée par la frontière | frontière | §3.18 |
| PW24 | FW2 | une fenêtre cachée de niveau supérieur reçoit `WM_DISPLAYCHANGE` et `WM_SETTINGCHANGE` (M7 : envoyés aux fenêtres de niveau supérieur ; qu'une fenêtre **cachée** les reçoive n'est pas écrit dans la page lue, lot `win32-pont-L1`) | `non vérifiée` — d'ici là, la relecture aux événements de la fenêtre et au réveil après un repos (§3.8) reste en place ; un avis manquant ne coûte qu'un retard | frontière | §3.8, §3.18 |
| PW25 | FW2 | l'inscription aux avis d'arrivée des appareils se fait sur cette fenêtre et se défait avant sa destruction (non relue, lot `win32-pont-L1`) | `non vérifiée` — l'arrêt désinscrit avant de détruire, sur le fil de la boucle | frontière | entrelacements |
| PW26 | structure : `HighResWaker` `Send` et `Sync` | réveiller un événement du système depuis un autre fil est permis, sur une poignée vivante (non relue, lot `win32-pont-L1` ; et si `windows` 0.62 marque lui-même ses poignées, aucune marque n'est posée) | `non vérifiée` — tant que la règle n'est pas lue, la marque n'est pas posée et FW1 n'est pas écrite (elle ne l'est que sur demande de B1) | frontière | invariant 2 |
| PW27 | structure : `RawStop` `Send` et `Sync` | signaler l'événement d'arrêt depuis un autre fil est permis, sur une poignée vivante (non relue, lot `win32-pont-L1` ; même réserve pour les marques de `windows`) | `non vérifiée` — le lot lit la règle avant de poser la marque ; si elle ne la permet pas, aucune autre voie sans réveil n'existe (tout signal d'un fil à l'autre passe par une poignée partagée) : le fil ne s'arrêterait qu'avec le processus, et ce serait un écart dit (le module `input` éteint en marche sous Windows garderait un fil endormi) | frontière | invariant 2 |
| PW28 | FW2 (`UISettings`) | le fil qui lit `UISettings` a son appartement WinRT initialisé, et l'initialisation se défait sur le même fil (non relue : la projection de `windows` l'initialise-t-elle d'elle-même ? lot `win32-pont-L1`) | `non vérifiée` — FW2 initialise l'appartement au début de sa boucle et le défait à sa fin ; `UISettings` n'est lu que sur ce fil | frontière | §3.18 |
| PW29 | FW7 (amendement 12) | chaque moteur d'exécution de GameInput se charge par son chemin complet, dans le dossier du système, celui du redistribuable installé ou celui de l'exécutable, jamais par la recherche ordinaire (GI4, lue, pour les trois ; **l'emplacement du redistribuable installé n'est pas écrit** dans les pages lues) | `non vérifiée` — l'emplacement se lit dans le chargeur du paquet (MIT) par `entrees-gameinput` ; d'ici là, seuls le dossier du système et celui de l'exécutable sont cherchés | frontière | §3.9 |
| PW30 | FW7 | la version de fichier de chaque moteur se lit par les fonctions de version de Windows, dans un tampon de la taille qu'elles annoncent (non relue, lot `entrees-gameinput`) | `non vérifiée` — tampon de la taille rendue, borné par la frontière ; une version illisible écarte ce moteur, dit | frontière | §3.9 |
| PW31 | FW7 | `GameInputInitialize` est exportée par un moteur assez récent ; un moteur qui ne l'exporte pas ne sert que la v0 (GI6, lue) | `contrôle` : pointeur nul → ce moteur est écarté → repli, dit | frontière | invariant 6 |
| PW32 | FW7, FW8 | l'ordre des méthodes des quatre interfaces de GameInput (la principale, celle d'un appareil, celle d'une lecture, celle du répartiteur ; v4 ; leurs noms exacts sont ceux de l'en-tête), leurs identifiants, la forme de leurs structures et la convention d'appel : **dans l'en-tête, pas dans les pages** | `non vérifiée` — **aucun appel avant que le lot les ait recopiés de l'en-tête de la version épinglée** (question 10 du §13.4), relus ligne à ligne par la conformité ; `gameinput_every_used_method_answers` sur la CI de Windows | frontière | §10, classe « interface » |
| PW33 | FW7 | l'interface demandée est la v4 ; un moteur qui ne la porte pas rend `E_NOINTERFACE` (GI6, lue) | `contrôle` : → repli, dit | frontière | invariant 6 |
| PW34 | FW7 | une copie d'une autre architecture rend `0x800700D8` (GI4, lue) | `contrôle` : → repli, dit | système | §3.9 |
| PW35 | FW7, FW8 | tant qu'un répartiteur est tenu, les rappels ne tombent que pendant `Dispatch` (GI8, lue : « tant que l'application tient le répartiteur, elle garde la main ») ; en v4, cela vaut aussi pour les premiers avis d'appareils, qui arrivent après l'inscription (GI12, lue ; PW48 couvre le cas contraire) | `possession` : la session tient le répartiteur de l'ouverture à sa destruction, et le prend **avant** de poser les rappels | frontière | §3.6 |
| PW36 | FW7 | l'état nommé par un rappel vit jusqu'au retrait du rappel ; retirer un rappel hors d'un rappel en cours n'attend pas (GI8, lue) | `possession` et `frontière` : l'état est une valeur épinglée de la session, retirée dans sa destruction, sur ce fil, hors de `Dispatch` | frontière | invariant 3 |
| PW37 | FW7, FW8 | un rappel ne déroule jamais une panique (règle du langage) | `frontière` : invariant 4 ; il ne fait que marquer une case bornée | — | invariant 4 |
| PW38 | FW7 | la poignée d'attente du répartiteur se ferme une fois (GI8, lue) | `possession` | frontière | invariant 1 |
| PW39 | FW8 | chaque appareil et chaque lecture tenus sont rendus exactement une fois | `possession` : un type qui rend à sa destruction | frontière | invariant 1 |
| PW40 | FW8 | la lecture suivante rend une erreur quand il n'y en a pas, quand l'appareil est parti, ou quand la lecture de référence a quitté l'historique (GI7, lue) ; **les codes exacts sont dans l'en-tête** | `non vérifiée` — tout code autre que « pas de suivante » finit le parcours de la case ; la sortie de l'historique se compte et resynchronise (§3.9) | frontière | §3.9 |
| PW41 | FW8 | l'état d'une manette s'écrit dans une structure de la forme de l'en-tête, par un pointeur valide (non lue) | `non vérifiée` — structure de la frontière, recopiée de l'en-tête, sa taille vérifiée par un essai ; aucun appel avant | frontière | §3.9 |
| PW42 | FW8 | la base de l'heure d'une lecture (GI7 : non écrite) | `non vérifiée` — paire d'horloges à chaque réveil ; refus d'une heure au-delà de `input.timestamp.max_skew_ms` (§3.9) | frontière | §3.9 |
| PW43 | FW7 | l'interface et ses objets ne s'emploient que sur le fil qui les a créés ; la règle de fils de GameInput n'a pas à être lue (GI12 la dit d'ailleurs plus large : tous ses objets sont « agiles ») | `type` : `GameInputSession` n'est pas `Send` | frontière | invariant 2 |
| PW44 | FW7 | GameInput ne prend pas l'inscription aux entrées brutes du processus quand on ne lui demande ni clavier ni souris (GI4 : sans son aide, il lit clavier et souris dans le processus ; par les entrées brutes, il prendrait l'inscription de FW2, M1) | `non vérifiée` — tenue d'ici là par le `contrôle` de PW7 (inscription relue, refaite, comptée) ; essai `gameinput_leaves_raw_input_registration_alone` sur la CI de Windows | frontière | §3.9 |
| PW45 | FW9 (P7) | les quatre moteurs bornés de 0 à 1 ; sans effet hors du focus ou sur un appareil parti (GI9, lue) | `frontière` : valeurs bornées par la frontière ; codée en P7 | frontière | §3.9 |
| PW46 | FW2, FW8 (amendement 12, point 11) | la façon dont la poignée d'attente du répartiteur se réarme : remise à zéro d'elle-même au réveil, ou baissée par `Dispatch` quand la file se vide, ou jamais (GI12, lue en entier : « signale quand du travail est disponible », rien de plus) | `non vérifiée` — la règle tient dans les deux premiers cas (travail restant repris par `Rearm::Again`, sans attendre de signal ; un réveil de trop ne coûte qu'une tranche vide) ; le troisième, et un `Dispatch` qui dirait « il reste du travail » sans rien livrer (point 25), sont **gardés** par un contrôle toujours actif (passages vides de suite comptés, qu'ils viennent d'un retour immédiat ou d'un `Again`, poignée déclarée bloquée au-delà de `input.gameinput.stuck_handle_wakes`, GameInput lu aux visées) ; `entrees-gameinput` lit l'en-tête et l'essai `gameinput_handle_rearms_after_dispatch` sur la CI de Windows le relève | frontière | §3.9, entrelacements |
| PW47 | FW7 (amendement 12, point 12) | après la dernière interface rendue, aucun fil du moteur d'exécution n'exécute plus son code, condition pour décharger sa bibliothèque (GI12 : non écrit ; seul son fil de travail par défaut est décrit, et GameInput y revient quand le répartiteur est rendu) | `non vérifiée` — **refusée pour toujours d'ici sa lecture : la bibliothèque n'est jamais déchargée avant la fin du processus** (invariant 1) ; aucun déchargement n'est écrit, donc aucun appel ne dépend de cette précondition ; si une source de Microsoft l'établit un jour, un amendement peut écrire le déchargement | frontière | invariant 1 |
| PW48 | FW7 (amendement 12, point 16) | le rappel d'appareils peut-il être appelé pendant son inscription, hors d'une tranche de `Dispatch` ? (GI12, lue en entier : en v4, l'énumération est toujours asynchrone, l'énumération bloquante est retirée) | `frontière` : l'état du rappel est épinglé et le répartiteur pris **avant** l'inscription ; un avis qui tomberait pendant l'appel tomberait sur ce même fil (le répartiteur tenu) et trouverait un état valide ; le rappel ne fait que marquer une case bornée (invariant 4) | frontière | §3.9, entrelacements |
| PW49 | FW7 (amendement 12, point 28) | un candidat chargé dont l'initialisation a échoué (aucune interface rendue) peut rester chargé à côté du moteur qui sert sans le gêner, et n'a lancé aucun travail qui dépende d'un appel de notre part (GI12 : rien n'est écrit) | `non vérifiée` — le candidat échoué n'est jamais déchargé (même raison que PW47) ni rappelé ; `entrees-gameinput` lit le chargeur du paquet (MIT) pour ce qu'il fait d'un candidat refusé, et l'essai `gameinput_failed_candidate_tries_the_next`, sur la CI de Windows avec deux moteurs présents, vérifie que le second sert ; si deux moteurs se gênent, le refus d'un candidat mène au repli plutôt qu'au suivant, par amendement | frontière | §3.9 |
| PA1 | FA1 | GameController et les observateurs sur la file principale se posent sur le fil principal (marqueur du fil principal d'`objc2`, fiche lue par `gpu.md` P154) | `type` : marqueur du fil principal en argument ; `GcWatch` n'est pas `Send` | frontière | §3.6 |
| PA2 | FA1 | un gestionnaire est copié quand il est posé (A2) et appelé sur la file de l'appareil, posée à la file principale (le défaut, non relu mot à mot, lot `apple-pont-L1`) | `non vérifiée` — la file est posée explicitement | frontière | §3.6 |
| PA3 | FA1 | les arguments que le système passe aux gestionnaires sont valides (A2, section de sûreté, lue) ; nous n'appelons jamais un gestionnaire rendu par une lecture | `frontière` | système | §3.9 |
| PA4 | FA1 | l'écrivain de l'anneau n'est jamais emprunté deux fois (file principale sérielle ; le gestionnaire ne fait pas tourner la boucle) | `contrôle` : emprunt vérifié ; un échec perd l'événement et le compte | frontière | invariant 4 |
| PA5 | FA1 | un appareil vit tant que ses gestionnaires sont posés ; ils sont retirés avant de le lâcher | `possession` : la frontière garde chaque appareil | frontière | invariant 3 |
| PA6 | FA1 | les jetons des observateurs sont gardés et retirés à l'arrêt | `possession` | frontière | invariant 3 |
| PA7 | FA1 | la base de temps de l'heure d'un événement de GameController (non relue, lot `apple-pont-L1`) | `non vérifiée` — l'heure de réception est prise d'ici là | — | §3.9 |
| PA8 | FA2 | l'arrêt se fait sur le fil principal | `type` : `GcWatch` n'est pas `Send` ; sa destruction a donc lieu sur son fil | frontière | invariant 2 |
| PA9 | FA3 | les lectures des réglages de l'espace de travail se font sur le fil principal, et leurs règles de sûreté (non relues, lot `apple-pont-L1`) | `non vérifiée` — marqueur du fil principal ; aucune lecture avant que le lot ait relu leurs fiches ; d'ici là, les faits sont absents avec leur raison | frontière | §3.18 |
| PA10 | FA4 | un observateur posé avec la file principale reçoit la notification sur le fil principal, et son jeton se retire avant que l'état qu'il nomme soit lâché (A5 dit la notification postée « sur l'acteur principal » ; la règle du retrait n'est pas relue, lot `apple-pont-L1`) | `non vérifiée` — la frontière garde les jetons et les retire à sa destruction, sur le fil principal ; `ScreenWatch` n'est pas `Send` | frontière | invariant 3 |
| PA11 | FA4 | les noms des notifications observées et l'objet qui les poste (l'application pour les écrans, A5 ; l'espace de travail pour l'accessibilité, page non relue, lot `apple-pont-L1`) | `non vérifiée` — d'ici là, l'accessibilité de macOS se relit au retour du focus, sans observateur | frontière | §3.8, §3.18 |
| PA12 | FA1 à FA4 (amendement 2) | chaque message natif, chaque classe et chaque fonction de la frontière d'Apple existe sur chaque système où sa ligne est compilée (macOS, iOS, iPadOS, tvOS, visionOS) ; un message plus récent que le plancher n'est appelé que derrière un contrôle de version (la liaison `objc2` ne porte pas la disponibilité de chaque message, comme `gpu.md` P207) | `non vérifiée` — tenue par la frontière : chaque appel propre à un système est sous la condition de ce système (FA3 et FA4 : macOS seul) ; le lot `apple-pont-L1` relit chaque message dans les en-têtes des SDK de la machine et en dresse la liste au rapport, que la conformité contrôle ; tvOS et visionOS ne sont pas compilés tant que leurs bibliothèques standard ne sont pas installées (`gpu.md` §13.1) | frontière | §3.5 |
| PN1 | FN1 | le chorégraphe se prend sur un fil qui a un `Looper` du NDK (D1, lue) | `frontière` : la boucle prépare son `Looper` du NDK d'abord ; `ChoreographerLoop` n'est pas `Send` | frontière | §3.6 |
| PN2 | FN1 | les fonctions des niveaux d'API 29, 30 et 33 existent sur l'appareil (D1, lue) | `contrôle` : chargées par nom ; absente → chemin inférieur, ou bloqué et dit | frontière | invariant 6 |
| PN3 | FN1 | les données d'un rappel ne survivent pas au rappel (D1, lue) | `frontière` : recopiées pendant le rappel | système | §3.12 |
| PN4 | FN1 | l'état nommé par un rappel en attente vit jusqu'à son tir ; un rappel d'image ne s'annule pas (D1 n'offre d'annulation qu'au rappel de cadence, lue) | `possession` et `frontière` : l'état vit dans une case d'une table de `present.choreographer.slots` cases qui dure tout le processus ; une case n'est reprise qu'après le tir de son rappel ; table pleine : aucun rappel neuf (§6) | frontière | invariant 3 |
| PN5 | FN1 | l'index d'une chronologie est inférieur à leur nombre (D1, lue) | `contrôle` | frontière | invariant 5 |
| PN6 | FN2 | le réveil vise un `Looper` vivant | `possession` : `Looper` retenu par le réveilleur jusqu'au dernier porteur | frontière | entrelacements |
| PN7 | FN3 | un rappel d'image ne se pose que depuis le fil de sa boucle (le chorégraphe est propre au fil, D1, lue) | `frontière` : la demande lève un drapeau et réveille la boucle, qui pose le rappel | frontière | §3.12 |
| PN8 | structure : `LooperStop` et `VsyncRequest` `Send` et `Sync` | réveiller un `Looper` depuis un autre fil est permis (règle du NDK non relue ; si `ndk` 0.9 marque lui-même son type de boucle étrangère, aucune marque n'est posée ; lot `android-pont-L1`) | `non vérifiée` — le lot lit la règle avant de poser la marque ; si elle ne la permet pas, la demande et l'arrêt ne se verraient qu'au rappel suivant de la boucle, qu'un écran éteint ne donne plus : ce serait un écart dit, et le module `present` éteint en marche sous Android garderait un fil endormi | frontière | invariant 2 |
| PX1 | FX1 | charger le chargeur OpenXR exécute du code d'une bibliothèque du système ; la sûreté de ce chargement dans la crate (non relue, lot `openxr-pont-L1`) | `non vérifiée` — module bloqué d'ici là | — | §3.17 |
| PX2 | — | retirée (numérotation gardée) : les exigences des extensions graphiques d'OpenXR passent à l'audit des crates-frontière de Vulkan et de Direct3D 12 de `gpu.md`, avec la création de la session (question 8 (a), DEC-251) | `retirée` | — | §3.17 |
| PX3 | — | retirée (numérotation gardée) : « l'appareil graphique survit à la session » se tient dans `gpu.md`, où vivent l'un et l'autre (question 8 (a), DEC-251) | `retirée` | — | §3.17 |
| PX4 | FX4 | l'ordre attendre (FX4), commencer et finir (`XrFrameGate` de `gpu.md`) de la boucle d'images, et ce que le runtime fait d'une image commencée et non finie (non relue mot à mot, lot `openxr-pont-L1`) | `non vérifiée` — l'ordre est tenu par la boucle de `t3dd_xr`, sur un seul fil (§3.17) ; les objets distincts de la crate pour attendre et pour la suite d'images (X1) | frontière | §3.17 |
| PX5 | — | retirée (numérotation gardée) : la chaîne d'images du runtime passe à `gpu.md` (P113), avec FX5 (question 8 (a), DEC-251) | `retirée` | — | §3.17 |
| PX6 | FX1, FX2, FX4 | l'ordre de destruction : la surface du runtime et ses chaînes (dans `gpu.md`) d'abord ; la session native, son instance et le chargeur ne meurent qu'après leur dernier usage (amendement 2) | `possession` — la session de la crate tient son instance (`SessionInner`, source d'`openxr` 0.22.0 lu par `gpu.md` le 2026-11-29) ; l'instance est une possession partagée qui tient son chargeur et ne le lâche qu'après la destruction de l'instance native (X2, lu le 2026-11-29) ; l'enveloppe, le flot et l'attente se lâchent dans n'importe quel ordre (`gpu.md` §3.20, point 5) | frontière | §3.17 |
| PX7 | structure : aucun objet d'OpenXR ne passe d'un fil à l'autre | le chargeur, l'instance, la session et ses parts (`gpu.md`) sont créés sur `t3dd-xr-frame` et n'en sortent pas (amendement 2 : `create_xr_session` est appelée sur ce fil, `gpu.md` §13.6) | `type` — aucune marque n'est posée à la main ; un type que la crate ne marque pas `Send` ne peut pas quitter le fil (le compilateur le refuse), et la règle du runtime sur le passage d'un fil à l'autre n'a pas à être lue | frontière | §3.17 |

**Comptes, recomptés par script le 2026-11-29, à l'amendement 2** : 15 fonctions, 50 préconditions (dont
trois marques `Send` ou `Sync` à poser à la main : PW26, PW27, PN8 ; PX7 n'en pose plus, aucun objet
d'OpenXR ne quittant `t3dd-xr-frame`) ; `non tenue` : 0 ; `retirée` : 3 (PX2, PX3, PX5, hors du
compte) ; `non vérifiée` : 29 (Windows 20 : PW1 à PW4, PW6, PW8 à PW12, PW17, PW18, PW21 à PW28 ;
Apple 6 : PA2, PA7, PA9, PA10, PA11, PA12 ; Android 1 : PN8 ; OpenXR 2 : PX1, PX4) ; tenues par le
type, la possession, la frontière ou un contrôle toujours actif : 21 (Windows 6 : PW5, PW7, PW13,
PW14, PW19, PW20 ; Apple 6 : PA1, PA3 à PA6, PA8 ; Android 7 : PN1 à PN7 ; OpenXR 2 : PX6, par la
possession, et PX7, par le type). À l'amendement 1 : 49 préconditions, 30 `non vérifiées`, 19 tenues.
**À l'amendement 12** (GameInput, comptées à la main le 2026-11-30) : 18 fonctions (FW7, FW8, FW9
en plus) ; **67 préconditions** (PW29 à PW45 en plus, toutes pour Windows) ; `non vérifiée` : **36**
(Windows 27 : les 20 d'avant, plus PW29, PW30, PW32, PW40, PW41, PW42, PW44) ; tenues : **31**
(Windows 16 : les 6 d'avant, plus PW31, PW33 à PW39, PW43, PW45) ; aucune marque `Send` ou `Sync` de
plus. **Après la troisième conformité** (amendement 12, points 11, 12 et 16 ; comptées à la main le
2026-11-30) : toujours 18 fonctions ; **70 préconditions** (PW46 à PW48 en plus) ; `non vérifiée` :
**38** (Windows 29 : les 27 d'avant, plus PW46 et PW47) ; tenues : **32** (Windows 17 : les 16
d'avant, plus PW48, par la frontière) ; Apple, Android et OpenXR inchangés (6, 1 et 2 non vérifiées ;
6, 7 et 2 tenues) ; aucune marque `Send` ou `Sync` de plus. **Après la quatrième conformité**
(amendement 12, point 28 ; compté à la main le 2026-11-30) : **71 préconditions** (PW49 en plus) ;
`non vérifiée` : **39** (Windows 30) ; tenues : **32** (inchangé).
Aucune précondition non vérifiée n'est appelée avant que son lot l'ait lue : chacune dit ce qui la
refuse d'ici là.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| un seul « pompage » des événements au début de chaque image | simple à raisonner (la spec le compte parmi ce qui est bien fait) | il lie l'âge de l'entrée à la cadence de l'image et fait vieillir ce qui arrive juste après lui (LAT-F2, LAT-F3) ; ici, la simulation lit à chaque frontière et l'image relit en début et avant la soumission |
| le conducteur reste sur le fil principal et vide les événements entre deux cycles | un fil de moins | un conducteur occupé à décider retarde la réception ; sous macOS et iOS, tout appel à une fenêtre doit de toute façon passer par le fil principal (W4) ; la règle unique « le fil principal ne fait que recevoir » vaut sur toutes les plateformes |
| la boucle des événements sur un fil dédié là où winit le permet (Windows, X11, Wayland, par `with_any_thread`, W3), le fil principal restant au conducteur | le conducteur sur le fil principal, comme en P1, sur ces plateformes ; un passage de fil de moins pour lui | deux règles selon la plateforme (sous macOS, iOS et Android, winit exige le fil principal) : deux manières de parler aux fenêtres, deux jeux d'essais, et un code de la façade qui dépend de la plateforme (DEC-117) ; le gain (aucun) ne se mesure pas : le conducteur dort sur son fil dédié comme sur le fil principal ; B6 pourrait rouvrir le choix si le fil principal y montrait un défaut |
| un fil d'entrée séparé du fil principal pour les événements de winit | « un fil dédié » à la lettre (T-LAT-10) | winit les livre sur le fil principal (W3) : un fil de plus ajouterait un passage et un réveil ; le fil principal **est** ce fil dédié, puisqu'il ne fait rien d'autre |
| une commande par événement, par la porte de `commandes.md` (lecture du JSON) | une seule entrée pour tout | à 8 000 Hz, une lecture et une validation par mouvement de souris ; et aucun moyen de sommer les axes sur le pas ; le chemin typé de la frontière garde l'estampille et l'ordre de la porte sans son coût (demande au §13.6) |
| les commandes de jeu produites par les producteurs, à l'arrivée | la latence la plus basse en apparence | la somme d'un axe sur le pas demanderait de changer une action déjà en file depuis un autre fil ; l'ordre entre producteurs ne serait plus total ; la frontière consomme de toute façon au même instant |
| deux lecteurs qui consomment le même anneau | la frontière et l'image liraient la même suite | un anneau à un écrivain n'a qu'un lecteur ; les sommes monotones et les derniers états donnent à l'image ce qu'il lui faut sans consommer |
| winit seul, sans chemin natif | aucune frontière | aucune heure du système (W7) ; sous Windows, les entrées brutes non tamponnées sur le fil de sa fenêtre |
| nos propres couches de fenêtres sur chaque système | l'heure du système partout, sans attendre winit | des milliers de lignes de frontière à la place d'une bibliothèque sûre et imposée ; **écartée par le mainteneur** (question 1 (a) du §13.4, DEC-251 : il garde winit) |
| SDL3 | fenêtres, entrées, manettes, heures, dans une bibliothèque | bibliothèque C à construire, non vérifiée aujourd'hui, écart à la pile qui demanderait des chiffres |
| gilrs seul pour les manettes | la pile imposée, rien à écrire | jusqu'à 8 ms d'âge sous Windows, et un appui plus bref perdu sans compte (G2, GI10) |
| MAILBOX par défaut (l'ancienne T-LAT-1) | aucune attente de la présentation | la carte rend des images jetées, et le rythme dépend d'un pilote naïf (LAT-F5) ; DEC-158 amende la technique |
| un limiteur qui dort sur un minuteur du conducteur | aucun signal de l'écran à lire | la précision de l'attente du conducteur est d'environ un quart de l'attente sous macOS (`frame.md` §3.5) : ce serait une saccade à chaque image ; le signal de l'écran la rend sans objet |
| deux images en vol toujours | plus de débit | une image de latence de plus quand le travail tient en une (S4) ; `auto` ne prend deux qu'à la mesure |
| présenter depuis un nœud du lot d'image | aucun fil de plus | l'acquisition attend sous Metal (`gpu.md` §3.2 P-12) : interdit sur un worker de l'image |
| rendre directement dans l'image acquise (`direct`) par défaut | une copie de moins | l'image s'acquiert **avant** le rendu, à l'opposé de « au dernier moment » ; pris seulement s'il est forcé |
| poser le lien d'affichage sur une boucle propre au fil de présentation | aucun passage par le fil principal | le fil de présentation attendrait dans la boucle d'Apple au lieu de son attente à lui, et ses autres réveils (image soumise, demandes) devraient y passer ; le fil principal, qui ne fait rien d'autre, sert le rappel avec pour seul écart son délai de réveil (non mesuré) ; B2 peut rouvrir le choix, mesure à l'appui |
| sous Apple, un rappel de ce design appelé par le délégué du lien à chaque image, pour réveiller le fil de présentation à sa façon | la présentation choisirait son moyen de réveil, et pourrait lire les heures dans le rappel | du code de ce design tournerait sur le fil principal à chaque image, et la frontière ne pourrait plus tenir « rien qui alloue, rien qui verrouille, rien qui attende » pour un code qu'elle ne connaît pas (`gpu.md` amendement 4, ligne 1) ; le `DisplayLinkSink`, qui ne porte que le fil à réveiller, suffit (§3.6) |
| sous Apple, un fil de présentation qui attendrait sur un canal borné à la place du puits (`recv_timeout`) | une attente de la bibliothèque standard, sans jeton à gérer | un fil qui attend s'inscrit sous le verrou du canal, que chaque dépôt du délégué prendrait alors sur le fil principal, à chaque image ; et ce fil ne pourrait plus attendre dans la même attente ses autres sources (avis, prêts, demandes) ; écarté aussi par `gpu.md` (amendement 4, ligne 1) |
| garder la surface vivante pendant une perte de la carte, pour laisser la dernière image à l'écran | la fenêtre ne montrerait pas un fond vide pendant la réouverture | la surface vit sur l'appareil perdu, qui doit se fermer avant de se rouvrir (`gpu.md` §3.21) ; la garder retiendrait l'appareil perdu ; la fenêtre, elle, est gardée (§3.7) |
| la caméra relue seulement au début de l'image | aucun nœud de plus | la durée de l'enregistrement et de l'encodage reste dans la latence de la caméra ; le verrou avant la soumission la retire pour un appel |
| le verrou de la caméra par la carte graphique par défaut | la caméra la plus fraîche | les règles de visibilité et de concurrence de l'écriture ne sont lues sur aucune API (§3.11) : promettre ce qu'aucun essai ne prouve est exclu |
| un lissage de la souris par défaut | des mouvements plus doux | latence et réponse non linéaire non choisies (LAT-F15, EX-12) |
| relire la liste des écrans à chaque image | les changements vus tout de suite | du travail à chaque image (D16) ; les avis du système, les événements de la fenêtre et le réveil après un repos suffisent |
| sonder la liste des écrans au repos, à intervalle | un écran branché vu même sans événement ni image | un réveil au repos (C-5, DEC-241) pour un changement qui n'importe qu'à la prochaine image ; là où le système donne un avis, il le donne sans réveil ; ailleurs, la relecture au réveil voit le changement à temps pour l'image qui suit |
| une couche d'entrées faite d'actions à part, de contextes empilés par priorité, de liaisons, de chaînes de modificateurs et de déclencheurs évalués à chaque image | la forme connue de plusieurs moteurs et bibliothèques (`etude-code-de-jeu.md` §4.3) | **exclue** (T-NON-47, DEC-206) ; et sur le fond : un second catalogue d'actions à tenir en accord avec celui des commandes, un ordre de pile qui décide à l'exécution, un coût par image qui suit le nombre d'actions et de liaisons, des durées mesurées au pas ; la forme du §3.10 retire les quatre |
| résoudre à l'exécution les conflits entre liaisons (la plus longue combinaison l'emporte, I3) | aucune erreur au chargement | une décision cachée, qui change selon ce qui est tenu ; ici, une ambiguïté se refuse au chargement en nommant les deux lignes, et le joueur la voit dans le menu de remappage |
| une zone morte par action (I2) | simple à déclarer | deux actions sur un même manche n'ont plus la même zone morte ; la zone morte est une propriété du manche physique du joueur : le profil de source |
| XInput par l'option `xinput` de gilrs | aucune lecture à écrire | son fil interroge toutes les 10 ms et sonde les cases vides chaque seconde (G3) : de l'âge, et des réveils au repos |
| dormir jusqu'au départ tardif sur toutes les plateformes, avec une marge fixe | un seul chemin | `frame.md` a mesuré un retard de réveil d'un quart de l'attente sous macOS, et aucune marge active ne suffit sous charge : une marge fixe ferait manquer des images ; ici, le signal de l'écran est le réveil, la marge vient de la précision mesurée, et l'image part au signal quand dormir ne gagne rien (§3.12) |
| une reprojection qui déplace aussi la position, avec remplissage | une caméra plus juste encore | brevets non lus par le conseil (T-NON-4) ; rotation seule |
| (amendement 12) garder XInput et gilrs comme chemin des manettes sous Windows en P2 | aucune licence de Microsoft à lire, aucun fichier à livrer | au repos, jusqu'à 16 ms avant le premier appui sur une manette XInput ; un appui de moins de 8 ms perdu sans compte sur toute autre manette, et sur toutes dès qu'une telle manette est branchée (§13.1) ; **remplacé par GameInput** (DEC-268) ; gardé comme **repli** quand GameInput manque |
| (amendement 12) les manettes HID par les entrées brutes, XInput gardé pour les manettes Xbox | aucun fichier à livrer ; le fil des entrées brutes existe déjà | l'option recommandée de la question des manettes ; **non retenue par le mainteneur** (DEC-268) ; elle demandait aussi une table des boutons par modèle, et sa propre part d'`unsafe` |
| (amendement 12) lire GameInput à chaque frontière et à chaque départ (sa lecture courante), comme XInput | aucun rappel, aucun répartiteur | un appui entre deux lectures serait perdu, comme avec XInput, et le fil se réveillerait au repos ; l'historique d'une demi-seconde, parcouru au réveil, retire les deux (GI7) |
| (amendement 12) laisser GameInput exécuter ses rappels sur son propre fil (le mode par défaut) | rien à attendre de notre côté | un fil de plus, hors de l'ordonnanceur, à une priorité que nous ne réglons pas (GI8), et un passage de fil par lecture ; le répartiteur rend ce travail à `t3dd-input-raw`, qui existe déjà |
| (amendement 12) mettre GameInput dans une cinquième crate-frontière | un audit à part | sa poignée d'attente devrait sortir d'une frontière pour entrer dans la boucle de FW2, de l'autre : un objet natif hors de sa frontière ; dans `t3dd_win32_bridge`, elle n'en sort jamais |
| (amendement 12) lier le chargeur `gameinput.lib` (MIT) | la règle de Microsoft telle quelle | une bibliothèque statique C++ et sa bibliothèque d'exécution dans chaque construction, téléchargées à la construction ; la règle tient en une fonction, refaite dans FW7 |
| (amendement 12) charger GameInput seulement au premier avis d'arrivée d'un appareil de jeu | rien de chargé sans manette | une manette Xbox passe par ses pilotes à elle (GI9), dont l'avis n'est pas lu : une manette risquerait de n'être jamais vue ; chargé à l'allumage, GameInput ne réveille rien sans lecture (§6) |
| (amendement 12) le clavier et la souris par GameInput aussi | l'heure du système pour eux aussi | DEC-268 porte sur les manettes ; leur chemin natif existe (entrées brutes, §3.9) ; le moteur d'exécution livré à côté du jeu lit le clavier et la souris par un processus d'aide, ou dans le processus (GI4), au risque de prendre l'inscription des entrées brutes (PW44) ; à peser par B6 sur une machine Windows |
| (amendement 12, point 11) vider toute la file à chaque réveil (`Dispatch` repris en boucle jusqu'à ce qu'il rende faux), sans quote-part | une seule règle, et aucun besoin de dire « rappelle-moi » à la boucle | une rafale de GameInput (une manette qui se branche, plusieurs manettes à 1 000 Hz) retiendrait les messages du fil, dont la souris brute, aussi longtemps que la file : la quote-part et `Rearm::Again` bornent ce retard à une tranche |
| (amendement 12, point 11) une poignée déclarée bloquée mène au repli (XInput et gilrs) | un chemin déjà écrit | le repli perd des appuis brefs (§13.1) là où GameInput, lu aux visées, n'en perd aucun tant que deux visées sont à moins d'une demi-seconde ; les visées existent déjà pour le seuil de réveil |
| (amendement 12, point 12) décharger la bibliothèque de GameInput à l'arrêt d'`input`, après la dernière interface | rien ne reste chargé d'un module éteint (DEC-101) | rien n'écrit qu'aucun fil du moteur d'exécution n'exécute plus son code à ce moment (GI12) : décharger serait un comportement indéfini possible depuis une fonction sûre ; le coût de la garder (la bibliothèque en mémoire, ses fils éventuels) est dit au §13.1 |
| (amendement 12, point 14) une zone morte de bruit au producteur (recentrer à 0 toute valeur proche du centre) | une manette posée ne réveillerait plus rien, même bruitée au-delà du plancher | elle change la valeur lue (EX-12 : rien de tel par défaut), et la zone morte est un choix du jeu, par joueur, dans la carte (§3.10) ; le plancher de changement ne change aucune valeur |
| (amendement 12, point 26 ; remplace la ligne « un seuil de réveil nul par défaut » du point 14) un seuil de réveil de GameInput posé au plancher par défaut | une manette posée sous le plancher ne réveillerait même plus le fil | la référence à laquelle GameInput compare le seuil n'est pas écrite (GI12) : un retour au neutre par petits pas pourrait ne déclencher aucun rappel, et la case garderait au repos une valeur fausse, ce que le plancher de réveil refuse ; il sera posé par amendement quand l'en-tête et B6 l'auront lu |
| (amendement 12, point 26) le plancher comme seuil de valeur (la case n'avance que si l'écart dépasse le plancher), la forme du point 14 | une manette posée ne change rien, nulle part | une valeur fausse peut rester pour toujours : une gâchette relâchée pas à pas, sur un octet, reste lue à 1/255, et un jeu qui teste « gâchette > 0 » la voit appuyée (quatrième conformité, M-P1) ; la case reçoit donc toujours la valeur exacte, et le plancher ne décide que de l'événement |
| (amendement 12, point 26) le plancher sur les seuls chemins de Windows | moins de lots touchés | la même manette rendrait d'autres événements sous macOS, Linux ou Android, et un réglage au nom général n'agirait que sous Windows (DEC-148) ; la fonction coûte une comparaison |
| (amendement 12, point 14) ne compter comme neuf, au conducteur, qu'un enregistrement qui change la carte d'entrées (après la zone morte) | une manette posée ne ferait jamais dessiner | la carte s'applique à la frontière du pas, après le critère du neuf de `frame.md` ; il faudrait appliquer la carte de chaque joueur avant de décider de réveiller, sur le fil de chaque producteur : un second chemin de la carte ; le plancher suffit au cas mesuré, et C-5 dira s'il faut plus |
| (amendement 2) sous tvOS et visionOS, prendre winit 0.31 en préversion (W8) | une fenêtre sous ces deux systèmes tout de suite, et une seule copie des liaisons d'Apple | une dépendance en préversion change sans contrat ; tout le reste du design s'appuie sur la 0.30.13 ; ces deux systèmes ne sont pas compilés de toute façon (`gpu.md` §13.1) : l'écart du §13.1 attend une version stable |
| (amendement 2) sous tvOS et visionOS, écrire notre propre chemin d'UIKit en attendant winit | une fenêtre sans attendre | la question 1 (a) (DEC-251) garde winit et écarte nos propres couches de fenêtres ; une frontière de plus, à auditer, pour un chemin que winit portera |
| (amendement 2) la couche du casque d'Apple reçue par la frontière d'Apple de ce design, puis passée à `gpu.md` comme une simple valeur | une crate-frontière de ce design reçoit déjà ce que le système donne au fil principal | c'est la voie (a) que DEC-251 a écartée : un pointeur natif hors de la frontière qui l'emploie ; la couche reçue va tout droit à la frontière Metal (§3.17, §13.6) |
| (amendement 2) un fil de présentation `t3dd-present-<n>` pour la sortie d'un casque, à côté de `t3dd-xr-frame` | la même règle que pour une fenêtre | l'attente d'image, le flot et la boucle de la couche ne sont pas marqués `Send` (`gpu.md` §13.3, P205) ; deux fils devraient s'échanger chaque image dans l'ordre attendre, commencer, acquérir, présenter, finir : un passage et un réveil de plus par image, près de l'échéance du runtime ; un seul fil les tient tous (§3.6, §3.17) |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| **C-7** latence de l'entrée à l'affichage | protocole ci-dessous | `bench/latence` | **médiane au plus 1,5 T et p99 au plus 2,5 T**, T la période de l'écran, sur la machine de mesure, à la caméra, une image en vol, à la cadence de l'écran ; la borne calculée du moteur étudié publiée à côté, dite calculée (question 3 (a) du §13.4, DEC-251 ; ligne de C-7 de `05-criteres-chiffres.md`, demandée au §13.6) |
| **C-6** régularité | intervalles entre heures d'affichage successives (côté écran) et entre départs d'image (côté moteur), hors échauffement ; erreur d'animation par image (§3.14) ; à la cadence de l'écran, à 60 Hz, au plafond à la moitié de la cadence, avec et sans fréquence variable, à une et deux images en vol | `bench/pacing` | écart-type du temps d'image < 0,5 ms ; 1 % les plus lents ≥ 90 % de la moyenne ; erreur d'animation publiée (p99) |
| **C-5** scène immobile, part de la présentation | présentations par seconde sans image neuve ; réveils du design par seconde | `bench/scene-immobile-gpu` (partie présentation) | 0 présentation ; **0 réveil** de nos fils sans redessin (le seuil de DEC-241), sauf les exceptions de la table « Les réveils au repos » du §6, chacune comptée à part, avec sa plateforme et la condition qui la fait (dans le repli de Windows : une manette XInput branchée, gilrs lancé ; Linux : gilrs) ; sans manette, et sous macOS : 0 réveil attendu ; **sous Windows par GameInput, 0 réveil de notre fait** : les réveils dus à des lectures d'une manette immobile, s'il y en a, comptés à part par modèle de manette (amendement 12) ; **et, manette posée, ce qui part à l'image** (amendement 12, point 14) : par modèle, lectures par seconde, enregistrements écrits, changements retenus sous le plancher, réveils du conducteur et images dessinées, au plancher par défaut et à 0 ; attendu : 0 image sous le plancher ; les fils propres du moteur d'exécution de GameInput, comptés à part (§13.1) |
| **C-2** zéro allocation | allocateur qui compte, fenêtre ouverte sur une image et sur un pas de `p2-fenetre`, entrées injectées, sans saisie de texte | `input_path_allocates_nothing`, `gameinput_path_allocates_nothing` (amendement 12 : la source GameInput d'essai, partout ; et sur la CI de Windows, le vrai moteur d'exécution), `present_loop_allocates_nothing`, `image_glance_allocates_nothing` | 0 allocation de notre code ; ce qu'alloue winit dans la fenêtre est relevé à part et publié (§13.2) ; GameInput a son propre tas, que l'allocateur qui compte ne voit pas : la CI de Windows publie à part la croissance de la mémoire privée du processus d'essai sur dix mille lectures, relevée hors du processus, et la dit comme telle (§3.9) |
| **C-3** zéro compilation après le chargement | changement de profil HDR en marche | `hdr_profile_change_compiles_nothing` | 0 |
| **C-8**, **C-9** | parité des surfaces ; couverture des réglages | tests de P1 | 100 % |
| **C-1** | construction incrémentale de `t3dd_input`, crate feuille | `bench/temps-de-build` | celui de P0 |
| **C-10**, **C-11** | ce design ne rend rien : rien à mesurer ici ; C-10 se lit en P3 en images **rendues** (T-LAT-15) | — | — |

**Le protocole de `bench/latence` (C-7).** Les pas, dans l'ordre :

1. **La machine et la commande** : la machine de mesure, son système, l'écran (modèle, définition,
   **cadence fixée** pour la série, fréquence variable allumée ou non), la commande, le commit ; un
   build sans instrumentation (DEC-094).
2. **La scène** : `examples/p2-fenetre` à partir d'`exemple-L2` : une commande d'entrée de visée
   (`look`, genre `motion`) liée à la souris par une ligne de la carte ; la caméra en tient le lacet.
   **Comment l'image en est une fonction pure, sans shader** : la mire est une bande panoramique plus
   large que la fenêtre ; chaque image copie dans l'image de sortie la fenêtre de la bande décalée de
   « lacet × pixels par radian » (modulo sa largeur), par une copie d'encodeur de copie (`gpu.md`
   §3.10), puis la présente par `copy`. **Aucune valeur en dur** : la largeur de la bande est celle
   de l'image de la mire, lue ; les pixels par radian sont une règle (la largeur de la bande pour un
   tour, ÷ 2π) ; la sensibilité de `look` est le profil de source de la souris dans la carte de
   l'exemple (`input/map.ron`), une donnée que le joueur règle par `input.shape.set`. À partir d'`exemple-L3`, la même règle par un rendu (une
   passe qui lit le bloc de la caméra), ce qui permet le cas « relue avant la soumission ».
3. **Le stimulus injecté** (série A) : un script appelle `input.event.simulate` avec un mouvement de
   souris à intervalles **qui ne sont pas un multiple de la période de l'écran** (fixés dans la
   fiche du banc), sur un nombre d'événements fixé ; chaque injection a son identifiant et l'heure
   de son acceptation. C'est **le même chemin** que l'entrée réelle (§3.10).
4. **Le stimulus réel** (série B) : la souris bougée par une personne ou un appareil, datée par le
   chemin de la plateforme (heure de réception, ou du système quand elle existe : la source d'heure
   est publiée avec le chiffre).
5. **La correspondance** : pour chaque événement, la première image **affichée** dont
   l'enregistrement de marqueurs le contient (§3.14 : identifiant d'injection, ou heure de l'entrée la
   plus récente lue). Latence = heure d'affichage rapportée − heure de l'événement, avec sa
   décomposition (événement → lecture, lecture → soumission, soumission → fin GPU, fin GPU →
   affichage).
6. **Les cas** : une et deux images en vol ; `fifo_paced` contre `mailbox` et `immediate` là où ils
   existent ; caméra relue au début de l'image seulement (dès `exemple-L2`) contre aussi avant la
   soumission (dès `exemple-L3`, qui demande `presentation-L4`) ; fréquence variable allumée et
   éteinte ; à la cadence de l'écran et à 60 Hz.
7. **Ce qui est publié** : médiane, p90, p99, maximum, par cas ; la part des heures d'affichage
   **estimées** (attendue nulle sous Metal avec `gpu.metal.presented_times = keep`, hors images
   lâchées par la borne de la garde, comptées ; toutes avec `estimate`) ; la latence de la caméra et celle d'une commande qui
   passe par la simulation (le personnage), séparément ; la machine.
8. **Ce que la mesure ne contient pas, écrit à côté du chiffre** (DEC-157, T-LAT-16) : la pile
   d'entrée du système avant l'heure de l'événement ; le balayage de l'écran et la réponse de la
   dalle après l'heure d'affichage rapportée. C-7 se publie comme **latence mesurée par le moteur**,
   jamais comme latence de bout en bout. **Face au moteur étudié** : ses marqueurs n'existent pas
   sous Metal (LAT-F8) et aucun capteur n'est pris (DEC-157) : sa latence ne se **mesure** pas ici ;
   le rapport publie à côté la borne **calculée** à partir de la spec (§6.2 : images de recouvrement
   et file de présentation), dite calculée.

**Les bancs de l'étude, et où ils tournent** (code et fiches écrits par un agent de mesures, `docs/gabarits/banc.md`, dans les lots `bancs-L1` à `bancs-L3` du §14) :

| Banc | Question | Machine |
|------|----------|---------|
| B1 `bench/pilote-de-rythme` | notre pilote contre un outil de fabricant ; une et deux images en vol ; carte à pleine charge puis à 70 % ; règle et hystérésis de `auto` ; marges du départ tardif | Metal ici ; Windows (Reflex, Anti-Lag 2) et Vulkan dès qu'une machine existe |
| B2 `bench/modes-de-presentation` | `fifo_paced`, `mailbox`, `immediate` : latence, images jetées, énergie ; lien d'affichage à une et deux images ; lien posé sur le fil principal contre une boucle propre | Metal ici ; Vulkan sur pilote réel |
| B3 `bench/reprojection-tardive` | coût et latence de la rotation tardive, largeur de la marge, artefacts de bord ; coût du verrou par la carte graphique | Metal, après le premier shader |
| B4 `bench/regularite` (fondu dans `bench/pacing`) | C-6 avec erreur d'animation, avec et sans fréquence variable ; marge du plafond variable | partout |
| B5 `bench/precision-limiteur` | précision de l'attente du fil de présentation à 60, 120, 240 et 480 Hz ; processeur brûlé par l'attente active | macOS ici ; Windows, Linux ensuite |
| B6 `bench/entree-haute-frequence` | coût d'une souris à 1 000 et 8 000 Hz sur son producteur ; âge de l'entrée par genre et par chemin (winit, natif, GameInput, gilrs, XInput) ; coût de l'interrogation de XInput sur une case vide ; écart de l'heure de réception à l'heure du système là où elle existe ; **sous Windows (amendement 12)** : par modèle de manette (Xbox filaire et sans fil, DualSense, Switch Pro, une manette HID générique), l'âge par GameInput contre le repli, les lectures produites au repos et ce qu'elles font dessiner (au plancher par défaut et à 0), le coût par lecture, le comportement de la poignée du répartiteur (PW46), les fils propres du moteur d'exécution, l'erreur de la paire d'horloges, ce qu'alloue GameInput, le moteur d'exécution de Windows d'origine contre celui du jeu | macOS ici ; Windows dès qu'une machine existe |
| B7 `bench/hdr-sortie` | coût de la passe de sortie en flottants de 16 bits et en PQ | Metal (EDR) ici |
| B8 `bench/latence-materielle` | conçu, non lancé (DEC-157) | — |
| B9 `bench/generation-images` | P3 | — |
| B10 `bench/carte-entrees` | coût d'un pas sans événement avec 10, 100 et 1 000 lignes ; coût d'un front ; précision d'un `held` et d'un `double` contre l'heure injectée ; coût de l'échange de la carte d'un joueur | partout (aucun appareil réel) |

**Le cas « garde des images présentées contre sans garde », sous Metal** (demandé par `gpu.md`
§13.6, amendement 5, ligne 13 ; porté par `bench/pacing`, le banc que `gpu.md` nomme et que son
réglage `gpu.metal.presented_times` cite en `to_measure` ; dans ce design, B2 est
`bench/modes-de-presentation`, et `bench/pacing` celui de C-6). Sous Metal, pour avoir les heures
vraies d'affichage, la surface garde chaque image présentée jusqu'à ce qu'elle ait son heure (P149).
Le cas fait varier : le nombre d'images de la couche (`maximumDrawableCount`) à 2 puis à 3, par
`present.layer_images` (§9 ; la règle `auto` est k + 1, et le banc la force pour séparer le nombre
d'images de k) ; avec
et sans lien d'affichage ; `gpu.metal.presented_times` à `keep` puis à `estimate`. Il relève, par
combinaison : les acquisitions qui attendent et celles qui expirent (comptes de la surface), les
mises à jour du lien sans image, les images lâchées par la borne de la garde, et la régularité de
C-6. **Ce qu'il tranche** : si la garde coûte une image à la couche, au-delà du bruit (DEC-103,
règle 9 de `05-criteres-chiffres.md`) (des acquisitions qui attendent ou expirent avec `keep`, et non
avec `estimate`, au plus grand nombre d'images), le retour du bloc
d'heures d'`addPresentedHandler:`, qui ne revient que par un amendement de `gpu.md`, la mesure à
l'appui (DEC-086) ; sinon, la voie sûre reste. Lot : `bancs-L1` ; sur la machine de mesure ; Metal
seulement, la question ne se posant pas ailleurs (`gpu.md`, ligne du réglage).

**Les essais.** Chacun est nommé là où le design le promet ; la liste, par crate :

- `t3dd_platform` : `window_off_costs_nothing`, `window_off_in_operation_costs_one_parked_thread`,
  `stale_window_handle_refused`, `window_native_destroyed_on_main_thread`,
  `shutdown_releases_surfaces_before_windows`, `window_visibility_requests_reach_the_system`,
  `focus_loss_releases_held_keys`, `cursor_recenter_never_jumps`, `pump_runs_no_engine_task`,
  `display_rate_read_not_assumed` (source d'écrans d'essai à 144 Hz), `display_list_read_is_bounded`,
  `window_conformance` (le jeu d'essais de §3.20, sur winit et la réalisation d'essai) — lot
  `fenetre-L1` ; `surface_released_before_suspend_returns` (poignée de main d'Android, simulée sur le
  backend de référence), `display_change_notice_rereads`, `idle_window_never_polls` — lot `fenetre-L2`.
- `t3dd_input` : `input_off_costs_nothing`, `device_slot_reused_with_new_generation`,
  `ring_overflow_resyncs_held_buttons`, `stamp_rejected_on_skew`, `board_read_is_bounded`,
  `input_path_allocates_nothing`, `input_conformance` — lot `entrees-L1` ; `input_age_same_for_every_kind`,
  `injected_input_takes_the_real_path`, `injected_motion_seen_by_image_glance`, `input_replay_is_exact`,
  `two_local_players_two_sources`, `sub_step_press_is_never_lost`, `input_map_round_trips`,
  `input_map_load_off_frame`, `input_map_reload_keeps_held_keys`, `input_map_swap_waits_for_image_glance`,
  `ambiguous_rows_refused_at_load`, `held_gesture_timed_on_event_clock`,
  `player_row_written_through_settings`, `single_player_uses_the_only_profile`,
  `players_without_profile_are_refused_by_name`, `idle_step_costs_one_compare_per_ring`,
  `mouse_smoothing_off_by_default`, `image_glance_allocates_nothing`, et, par l'amendement 12 points
  26 et 27 : `resting_pad_noise_under_floor_writes_nothing` (une manette posée qui rapporte un bruit
  sous le plancher : aucun enregistrement, la case prend la valeur exacte, rien de neuf pour le
  conducteur ; au-dessus, un enregistrement à sa valeur exacte), `slow_drift_crosses_the_floor`,
  `trigger_released_step_by_step_reads_zero`, `axis_value_read_is_exact_under_the_floor`,
  `pad_path_falls_back_when_gameinput_is_missing`, `pad_path_blocks_when_fallback_is_refused`,
  `pad_path_forced_by_setting`, `windowless_auto_loads_no_pad_path` (sans fenêtre, `auto` vaut
  `off`), `xinput_path_off_windows_reads_as_auto` — lot `entrees-L2` ;
  `pad_thread_only_where_gilrs_serves`, `gilrs_threads_counted_after_stop` — lot `entrees-L3` ;
  `gameinput_brief_press_gives_two_fronts`, `gameinput_age_is_that_of_a_key`,
  `gameinput_reading_keeps_its_system_time`,
  `gameinput_history_lost_is_counted_and_resynced`, `gameinput_departure_releases_held_buttons`,
  `gameinput_buttons_map_by_position`, `gameinput_rest_wakes_nothing`,
  `gameinput_path_allocates_nothing`, `gameinput_missing_runtime_falls_back`,
  `gamepad_status_tells_the_path_and_its_reason`, et, après la troisième conformité (amendement 12,
  points 11 et 25) : `gameinput_work_left_is_resumed_without_wait` (une source d'essai dont la
  tranche laisse du travail : rappelée sans attendre, le relâché d'une manette immobile écrit à la
  tranche suivante), `gameinput_stuck_handle_falls_back_to_aims` (une poignée d'essai qui reste
  levée file vide, puis un `Dispatch` d'essai qui dit toujours « il reste du travail » sans rien
  livrer : déclarée bloquée après `input.gameinput.stuck_handle_wakes` passages vides, puis lue aux
  visées, rien perdu, l'état dit) — lot `entrees-gameinput` (amendement 12) ;
  `one_press_one_front_per_platform`, `pad_kind_has_one_producer_on_windows`,
  `xinput_unseen_change_is_counted`, `xinput_read_aimed_before_each_use` — lot `entrees-L4`.
- `t3dd_win32_bridge`, pour GameInput (amendement 12 ; lot `entrees-gameinput`) :
  `gameinput_session_is_not_send` (compilation), `gameinput_callbacks_removed_before_their_state`,
  `gameinput_departure_during_walk_releases_once`, `gameinput_runtime_stays_loaded_after_the_session`,
  `gameinput_reopens_the_same_runtime`, `gameinput_device_callback_state_pinned_before_registration`,
  `gameinput_loader_searches_only_known_dirs`, `gameinput_wrong_machine_falls_back`,
  `gameinput_failed_candidate_tries_the_next`,
  `gameinput_refuses_an_older_api` — sur la CI de Windows, avec un moteur d'exécution d'essai quand
  la frontière le permet ; et, **le vrai moteur d'exécution présent sur la CI de Windows** (question 10
  du §13.4), sinon sautés et dits : `gameinput_every_used_method_answers`,
  `gameinput_runtime_rest_wakes_nothing` (dix secondes sans lecture : aucun signal de la poignée),
  `gameinput_handle_rearms_after_dispatch` (PW46 : la poignée après une tranche qui vide la file,
  puis après une tranche qui en laisse ; le comportement relevé au rapport),
  `gameinput_runtime_threads_counted` (les fils du processus avant le chargement, la session
  ouverte sans manette, avec une manette synthétique, après l'arrêt d'`input` : la liste au rapport),
  `gameinput_synthetic_pad_reaches_the_ring` (une manette synthétique par l'interface
  d'automatisation de la version 4.1, GI1, si elle sert sans redistribuable installé `[à vérifier]`),
  `gameinput_leaves_raw_input_registration_alone`.
- `t3dd_present` : `present_off_costs_nothing`, `every_present_wait_is_bounded`,
  `lost_image_is_counted_with_reason`, `no_wait_on_frame_threads_for_present`,
  `present_loop_allocates_nothing`, `resize_never_waits_for_gpu_idle`,
  `notice_ring_never_fills_when_present_thread_lags`, `apple_surface_loan_round_trip`,
  `surface_loan_keeps_the_rendered_image`, `apple_surface_destroyed_on_main_thread`,
  `metal_child_view_hosts_the_layer_on_winit_view` (sur
  la machine de mesure : la vraie vue de winit, adossée et sans couche à elle, reçoit la vue fille
  de `gpu.md` sous ses sous-vues, et les clics, le curseur et le redimensionnement passent ; l'essai
  de `gpu.md` du même objet tourne sur une vue nue dans `metal-pont-L1`. **Sur une machine sans
  écran ni carte au plancher**, CI comprise, il se dit « skipped » sans paniquer, comme les essais
  à carte de `gpu.md` (amendement 2, ligne 23) : `tools/check.sh` ne casse pas, et la preuve est
  tenue par le contrôle complet d'avant fusion sur la machine de mesure), `present_stop_keeps_windows`,
  `restart_never_makes_two_surfaces_on_one_window`, `failed_output_restarts_a_bounded_number_of_times`,
  `stale_layer_image_is_replaced_once`,
  `present_reload_recreates_surfaces_in_kept_windows`,
  `failed_present_thread_hands_its_surface_to_the_main_thread` — lot `presentation-L1` ; `idle_present_thread_sleeps`, `in_flight_auto_switches_with_hysteresis`,
  `fixed_display_cap_uses_integer_divisor`, `vrr_cap_below_range_top`,
  `missed_image_never_doubles_present`, `present_mode_change_without_restart`,
  `present_mode_change_is_announced`, `late_start_goes_at_signal_when_wait_is_imprecise`,
  `late_start_margin_comes_from_measured_wait`, `system_image_requests_coalesce_into_one_image`,
  `present_passes_no_target_time_while_a_link_serves`, `link_settings_go_through_the_control`,
  `present_thread_rereads_the_link_after_every_park`, `display_link_ends_and_comes_back_with_its_surface`,
  `device_loss_keeps_windows_and_recreates_surfaces` — lot `presentation-L2` ;
  `late_marker_never_lands_in_a_reused_slot`, `milestone_is_read_with_its_image`,
  `markers_always_written` — lot `presentation-L3` ; `camera_relatched_before_submit`,
  `hdr_profile_change_compiles_nothing` — lot `presentation-L4`. Tous sur le backend de référence de
  `gpu.md`, avec une source de rythme d'essai (heures inventées), en CI sur les trois systèmes.
- `t3dd_vendor_latency` : `vendor_sleep_called_on_present_thread`, `markers_posed_with_module_off` —
  lot `basse-latence-L1`.
- `t3dd_xr` : `gaze_and_hands_never_logged` ; `xr_busy_retry_is_bounded_by_the_runtime_deadline`
  (amendement 2 : la règle de la reprise, une fonction sûre essayée sans runtime ni casque, avec un
  appel d'essai qui rend `gpu.queue_busy` un nombre choisi de fois et une échéance inventée : la
  reprise cède son tour et refait l'appel tant que l'échéance moins la marge n'est pas passée,
  s'arrête à la borne, compte `busy_retries` et `busy_lost`, rend `LostReason::RuntimeQueueBusy`,
  et ne prend aucun verrou ni sommeil) ; `xr_card_refusal_is_returned_unchanged` (amendement 2 :
  un refus `gpu.path_blocked { capability: "xr_session" }` de la création de la session revient
  tel quel par `xr.session.create`, sans être changé en `xr.blocked` ; la création est remplacée
  par une fonction d'essai, sans runtime) — lot `xr-L1` ;
  `xr_compositor_blocked_until_a_layer_is_received` (amendement 2 : sous visionOS, sans couche
  reçue, `xr.session.create` rend `xr.blocked { reason: "compositor_layer_not_received" }` avant
  tout appel à `gpu.md` ; la décision est une fonction sûre, essayée sur toute machine) — lot `xr-L2`.
- `t3dd_openxr_bridge` : les essais des entrelacements et des classes du §10 — lot `openxr-pont-L1`.
  L'essai `xr_session_refused_until_audited` est à `gpu.md`, avec la création de la session
  (question 8 (a), DEC-251) : réécrit par les retouches de son amendement 7, il couvre les trois
  frontières, Metal compris (F34), sans instance ni runtime ; ses essais qui ont besoin d'une
  instance prennent `openxr` avec `loaded` en dépendance d'essai, sur le runtime de simulation là où
  il tourne, sinon sautés et dits : **`xr-L1` ne les porte pas**, et ne dépend pas d'`openxr-pont-L1`
  pour eux (amendement 2).
- frontières : les essais des entrelacements et des classes du §10, sous les sanitiseurs de leur
  plateforme quand l'outil le permet — chacun dans le lot de sa frontière.

**Ce que prouvent les essais du lien d'affichage et des fins de la surface, et comment ils
tournent hors d'Apple.** Le chemin d'Apple (prêt sans retour, réglages par le contrôle, réveil par
le lien) n'est pas choisi à la compilation : il est pris quand la surface l'exige (Metal) **ou
quand l'essai le force**, par la réalisation d'essai de `WindowBackend` (§3.20), qui joue le fil
principal et compte ce qu'elle a fait sur ce fil. Le lien et son contrôle sont vus du fil de
présentation par deux ports privés de `t3dd_present` (des traits de la crate, jamais publics) :
`LinkUpdates` (que la surface de Metal remplit par `link_update`, et l'essai par une `ArrayQueue` d'une
place, la plus récente gagnante, et `Thread::unpark`, U1) et `LinkControlPort` (que `DisplayLinkControl` remplit, et l'essai
par un enregistreur qui note le fil de chaque appel). Hors d'Apple, ces essais tournent donc en CI
sur le backend de référence ; sur la machine de mesure, ils tournent aussi sur Metal.
- `apple_surface_destroyed_on_main_thread` (`presentation-L1`) : à la fermeture d'une fenêtre, la
  surface passe par la case de prêt sans retour ; le fil principal invalide le lien **avant** de
  retirer la vue fille, puis la surface lâche son porteur de la fenêtre, **puis** le fil principal
  lâche le sien ; aucune surface n'est lâchée par le fil de présentation. (Ce que devient le lien
  est à `display_link_ends_and_comes_back_with_its_surface`, `presentation-L2`.)
- `device_loss_keeps_windows_and_recreates_surfaces` (`presentation-L2`, qui dépend aussi de `gpu-L8`, où la réouverture s'écrit ; le chemin qu'il essaie est celui de `presentation-L1`) : une perte de la carte
  provoquée sur le backend de référence, avec `gpu.lost.policy = reopen` : les fenêtres gardent
  leurs identifiants et leurs générations et restent ouvertes ; l'arrêt de `present` rend la main
  sans attendre (sa durée dans le lot de service est relevée contre la part de S3) ; chaque
  surface est détruite une fois, par le fil principal ; après la réouverture, une surface neuve par
  fenêtre, jamais deux à la fois, et une image par fenêtre.
- `present_stop_keeps_windows` (`presentation-L1`) : `module.disable present` : les fenêtres
  restent ouvertes et leurs entrées lues ; plus aucun fil de présentation (`task.thread.list`),
  aucune image due, aucun réveil de nos fils pendant la fenêtre de l'essai ; `module.enable present`
  rend une surface et une image par fenêtre.
- `present_reload_recreates_surfaces_in_kept_windows` (`presentation-L1`) : un réglage appliqué par
  rechargement (`present.wait.method`) : mêmes fenêtres, surfaces et fils neufs, une image chacune.
- `failed_present_thread_hands_its_surface_to_the_main_thread` (`presentation-L1`) : une source de
  rythme d'essai rend une erreur, puis, dans un deuxième cas, panique, et, dans un troisième, la
  sortie est arrêtée par le jeton pendant un prêt de taille (l'essai déroule la panique,
  comme le jeu livré) : dans les trois cas, la surface passe par la case de prêt marquée « à
  détruire », sans la file des demandes, et le fil principal la détruit ; la fenêtre reste ouverte.
  Puis les mêmes fins **pendant un prêt** : une panique pendant un prêt de création, et une pendant
  un prêt de taille ; le fil principal, en finissant l'appel, trouve le mot « orpheline » et
  détruit la surface au lieu de la rendre (la surface tout juste créée comprise) ; à la fin de
  l'essai, aucune surface, aucune entrée de la frontière et aucun prêt ne restent (`present.output.list`).
- `restart_never_makes_two_surfaces_on_one_window` (`presentation-L1`) : un `module.enable present`
  posé juste après un `module.disable present`, avant que le fil principal ait fait la destruction
  (l'essai retient la réalisation d'essai de la boucle un tour), puis, dans un second cas, **l'ancien
  fil retenu dans un appel de présentation d'essai qui ne rend pas** : le fil neuf ne pose aucune
  demande de création tant que son échange « aucune surface » → « prêtée » (ailleurs : → « chez le
  fil de présentation ») échoue, il est réveillé par celui qui libère la case, et non par une
  relecture, et il n'a consommé aucune reprise ; à aucun moment deux surfaces ne tiennent la même
  fenêtre ; `present.output.list` passe par `releasing` (« ancienne surface pas encore remise »),
  `creating`, `running` ; le jeton d'arrêt du fil neuf le sort de son attente.
- `failed_output_restarts_a_bounded_number_of_times` (`presentation-L1`) : une source d'essai qui
  échoue à chaque départ : la sortie est relancée par `present.output.restart` posée en interne
  (`reason = failure`), qui avance le compte d'un, `present.output.max_restarts` fois et pas une de
  plus, chaque reprise comptée, écrite au journal et dite par `present.output_restarted`, chaque
  échec par `present.output_failed` ; puis la sortie reste `failed`, `present.status` dit la cause,
  le compte et la commande ; `present.output.restart` lancée de dehors (sans `reason`) la relance et
  remet le compte à zéro ; une source qui échoue après `present.output.healthy_run_ms` de marche
  (une horloge d'essai) voit son compte repartir de zéro ; avec `stay_failed`, aucune reprise ; un
  arrêt par le jeton ne pose aucune reprise.
- `stale_layer_image_is_replaced_once` (`presentation-L1`) : une image de la couche dont la taille
  a changé est refusée `gpu.surface.image_stale` ; ce design en prend une seule autre dans le même
  tour (sans lien) et présente l'image rendue sur `compose`, ou la compte `Lost(Recreating)` sur
  `copy` ; jamais deux reprises dans un tour.
- `display_link_ends_and_comes_back_with_its_surface` (`presentation-L2`) : les clauses du lien des
  fins de la surface : à la fermeture d'une fenêtre, à l'arrêt et au rechargement de `present`, le
  lien est invalidé avant le retrait de la vue fille, et un réglage de l'ancien contrôle est refusé
  `gpu.surface.link_ended` ; au rallumage, un lien neuf, posé avec la poignée du fil neuf, réveille
  ce fil ; jamais deux liens sur une fenêtre. Hors d'Apple, par les deux ports privés ; sur la
  machine de mesure, sur Metal.
- `link_settings_go_through_the_control` (`presentation-L2`) : pause, reprise, bascule de k et
  changement de plage passent par le contrôle, chaque appel sur le fil principal, **sans aucun prêt**
  (le compte des prêts ne bouge pas, `present.loan_delayed` reste nul) ; un réglage après la fin de
  la surface est refusé `gpu.surface.link_ended`, jeté et compté (`link_setting_refused`) ; une file
  des demandes pleine garde la dernière valeur voulue et la réessaie au tour suivant
  (`link_setting_retried`) ; une plage refusée laisse la valeur d'avant, dite.
- `present_passes_no_target_time_while_a_link_serves` (`presentation-L2`) : tant que la surface a
  un lien (qui tourne, en pause, ou qui ne sert que de signal), le fil de présentation passe
  `target` vide à `present` ; sans lien (`[clock]` forcé à `timer`, ou lien refusé à la création),
  l'heure visée revient ; et la réaction au refus `gpu.surface.target_time_with_link`, une fonction à
  part, essayée en lui donnant ce code, compte `target_time_refused` et présente l'image tenue par
  un second appel, sans heure, dans le même tour. L'essai du même objet côté frontière,
  `display_link_image_is_never_presented_at_a_time`, est celui de `metal-pont-L1` (`gpu.md`).
- `present_thread_rereads_the_link_after_every_park` (`presentation-L2`) : l'essai joue les deux
  pas du délégué (dépôt, puis `unpark`) à chacun des trois moments de l'entrelacement du §3.6
  (avant la lecture, entre la lecture et le sommeil, pendant le sommeil) et pendant l'attente
  précise : le fil voit chaque mise à jour et n'atteint jamais sa borne avec une mise à jour en
  attente ; un garde-fou de l'essai, qui n'est pas la mesure, le fait échouer s'il reste garé. Il
  ne dépend que de la bibliothèque standard : il tourne tel quel sur les trois systèmes de la CI.
  Celui de la frontière, `display_link_wakes_the_present_thread`, est à `metal-pont-L1`.

**L'exemple `examples/p2-fenetre`**, en trois lots (§14), jusqu'à ce que demande le brief de P2
(« une fenêtre, un rendu bindless minimal, une caméra à late latching ») :
1. `exemple-L1`, **le premier résultat visible** : une fenêtre qui montre la mire de
   `p2-image-d-essai` par le chemin `copy` de `gpu.md` ; pilotable par commandes (`window.*`,
   `input.event.simulate`, `present.status`) et lançable sans fenêtre (§3.19) ; aucune caméra ;
2. `exemple-L2` : la mire en bande panoramique, décalée par le lacet d'une caméra que pilote la
   commande `look` (une ligne de la carte de l'exemple), lue au début de l'image : l'image est une
   fonction pure du lacet, sans shader (protocole de C-7, pas 2) ;
3. `exemple-L3` : un rendu bindless minimal (une passe qui lit le bloc de la caméra par son adresse
   dans l'anneau d'envoi), et la caméra relue juste avant la soumission ; il attend les premiers lots
   de `render-graph.md` et de `shaders-et-pipelines.md`. **L'exemple entier est un critère de la
   porte de P2** (amendement 9) : la porte attend `exemple-L3` ; aucun arrêt à `exemple-L2`.

**Modules au choix** (DEC-101) : les trois essais « éteint ne coûte rien » ci-dessus ; le poids de
chaque module dans un jeu livré, avec et sans lui, se publie au rapport, mesuré par la taille du
binaire de `examples/p2-fenetre`.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief ou aux règles

| Écart | Coût | Ce qui le lèvera |
|-------|------|------------------|
| **T-LAT-3 (MUST), la partie « la carte relit la caméra à l'exécution »** n'est pas prise par défaut : les règles de visibilité et de concurrence de l'écriture ne sont lues sur aucune API (§3.11) | la caméra garde l'âge de l'intervalle entre la soumission et l'exécution par la carte (non mesuré) | le lot `presentation-L4` lit les règles de chaque API ; **l'écart est accepté pour la porte de P2** (question 6 (a) du §13.4, DEC-251) |
| **les fils de gilrs** : la règle veut que les bibliothèques tierces passent par l'ordonnanceur ; gilrs crée les siens (G2) | jusqu'à trois fils hors de l'ordonnanceur, listés, **seulement là et tant que gilrs sert** (Linux ; Windows, en repli seulement, tant qu'une manette que XInput ne voit pas est branchée ; macOS s'il est forcé) ; ce qui les arrête sous Linux et macOS quand son objet est lâché n'est pas lu (G2 ; sous Windows, sa destruction attend son fil, GI10) | les chemins natifs (GameInput sous Windows, amendement 12 ; GameController) ; le lot `entrees-L3` lit la fin des fils de gilrs ; un chemin à nous sous Linux si la question 5 le choisit |
| **les fils propres du moteur d'exécution de GameInput** (amendement 12, point 13) : la même règle (« les bibliothèques tierces passent par l'ordonnanceur ») ; GameInput a par défaut un fil de travail à lui, de priorité au-dessus de la normale, qui n'exécute pas nos rappels tant que notre répartiteur est tenu, et vers lequel il revient quand le répartiteur est rendu (GI12) ; ses autres fils ne sont pas écrits | des fils hors de l'ordonnanceur, en nombre et en réveils inconnus, sous Windows seulement, **dès l'allumage d'`input`, même sans manette**, et **jusqu'à la fin du processus**, même après l'arrêt d'`input` (la bibliothèque n'est jamais déchargée, PW47) ; ni leur priorité ni leur cœur ne se règlent | le compte sur la CI de Windows (`gameinput_runtime_threads_counted`, `task.thread.list`, fils vus : avant le chargement, la session ouverte sans manette, avec une manette, après l'arrêt d'`input`), dit au rapport de P2 ; C-5 compte leurs réveils au repos sur une machine Windows ; s'ils réveillent au repos sans manette, une question au mainteneur : charger GameInput seulement au premier avis d'appareil de jeu (l'alternative écartée au §11, au risque d'une manette jamais vue) |
| **DEC-101, « choisi mais éteint, il ne coûte rien », pour `input` éteint en marche sous Windows** (amendement 12, point 12) : la bibliothèque de GameInput n'est jamais déchargée avant la fin du processus (PW47) | après l'arrêt d'`input`, la bibliothèque reste en mémoire (taille non lue) avec les fils que son moteur d'exécution y garderait ; aucun appel de notre code, aucune interface tenue ; un module `input` jamais allumé, ou un chemin des manettes à `off`, ne charge rien | **la décision du mainteneur** : cet écart touche une promesse faite à l'utilisateur (DEC-101), et DEC-233 la lui laisse : **question 11 du §13.4** (point 30 ; option recommandée : l'accepter jusqu'à la lecture de PW47) ; elle est posée avec la question 10, au départ du lot, avant tout code, et le lot ne fusionne pas avant la réponse ; puis une source de Microsoft qui établisse qu'aucun fil du moteur d'exécution n'exécute plus son code après la dernière interface rendue (PW47) : un amendement écrit alors le déchargement |
| **C-5, « sans redessin : aucun réveil »** (DEC-241) : des exceptions au repos (table « Les réveils au repos », §6) | sous Windows, **dans le repli seulement** (GameInput absent ; amendement 12) : un réveil par `input.pad.rest_poll_ms` tant qu'une manette XInput est branchée, et 125 réveils par seconde du fil de gilrs tant qu'une manette que XInput ne voit pas est branchée ; sous Linux (et là où gilrs sert), un réveil par `input.pad.idle_wait_ms` du fil des manettes ; sous Windows par GameInput, aucun réveil de notre fait ; mais **une manette posée dont le bruit dépasse le plancher des axes** (`input.gamepad.axis_change_floor_permille`, 3 ‰, un plancher de réveil, sur toutes les plateformes ; point 26) **fait encore écrire des enregistrements, donc réveiller le conducteur et dessiner**, à la cadence des rapports de l'appareil (§3.9, amendement 12 point 14) ; sous le plancher, aucun événement et rien n'est dessiné, mais **le fil de GameInput se réveille à chaque lecture** (le seuil de réveil n'est pas posé par défaut, point 26) ; qu'un appareil immobile produise des lectures, et de quelle amplitude, n'est pas connu ; poignée du répartiteur déclarée bloquée : un réveil par `input.pad.rest_poll_ms` (§3.9) ; non mesurés | Windows : GameInput, qui sert dès P2 (DEC-268) et ne réveille qu'à l'arrivée d'une lecture ; une manette posée : le plancher et le seuil de réveil (§3.9), montés par le joueur ou le jeu si C-5 et B6 montrent, par modèle, qu'une manette posée fait dessiner au plancher par défaut ; Linux : une lecture des appareils du noyau en Rust sûr, arrêtable sans réveil (l'option (b) de la question 5, non retenue par DEC-251) |
| **DEC-101, `window` éteint en marche** : le conducteur reste sur son fil dédié, le fil principal dort dans la boucle du système (§3.3) | la pile d'un fil ; aucun réveil de notre code ; ce que le système livre à une application sans fenêtre n'est pas lu (publié par `window_off_in_operation_costs_one_parked_thread`) | une boucle que winit laisse quitter sur toutes les plateformes ; ou un choix du mainteneur de rendre ce cas au démarrage seulement |
| **Écart déclaré du repli des manettes sous Windows (DEC-268, 2026-11-30, qui remplace DEC-263 ; amendement 12)** : GameInput sert les manettes sous Windows dès P2 et tient EX-11 et EX-14 sans exception (§3.9) ; **l'écart ne vaut plus que pour le repli**, c'est-à-dire quand le moteur d'exécution de GameInput **manque sur la machine** ou refuse l'API v4 (aucun moteur trouvé ; un moteur trop ancien ; une autre architecture ; un échec de chargement), **et** que `input.gamepad.fallback = allow` (défaut) ; avec `block`, il n'y a pas d'écart : les manettes sont bloquées, dites. **Sa portée réelle, dite telle quelle (amendement 12, point 15) : ce repli n'est pas un cas rare.** Le moteur d'origine de Windows ne porte vraisemblablement pas l'API v4 (un moteur trop ancien pour exporter la fonction d'initialisation ne sert que la v0, GI6 ; ce que porte celui de Windows 10 et 11 est à relever sur une machine Windows, B6) ; **pendant tout P2, rien ne livre les fichiers de GameInput avec un jeu** (l'export est en P8) : **pendant tout P2, le repli est donc vraisemblablement le cas général sous Windows**, sauf sur une machine où le redistribuable a été installé à la main (GI5). **La question 9 est tranchée** (DEC-273, 2026-11-30 : livrer les deux fichiers) : **à partir de l'export Windows de P8**, chaque jeu livre les fichiers par défaut, et GameInput sert alors sur toutes les machines qui portent l'une de ses architectures (x64, Arm64 ; GI1) ; le repli ne reste qu'à un jeu dont l'auteur retire les fichiers (le réglage du projet, dit à l'export), à une machine sous une version de Windows trop ancienne pour GameInput (avant Windows 10 19H1, GI1), et à un échec de chargement. **D'ici P8, un développeur qui veut GameInput sur sa machine le pose lui-même** : il installe le redistribuable de Microsoft (la commande d'installation pour le développement que Microsoft donne, GI5), ou il copie les deux fichiers du paquet de Microsoft à côté de l'exécutable de son jeu ; le moteur les prend d'eux-mêmes (§3.9) et `input.gamepad.status` dit lequel sert ; ce design ne télécharge ni n'installe rien. DEC-268 a été prise sur « aucun appui perdu » : sous Windows, en P2, cela ne vaut que là où GameInput sert. Dans ce repli, sous Windows seulement, les conséquences, toutes. **(1) L'âge d'une entrée, contre EX-11** : (a) une manette **XInput, en jeu** : lue juste avant chaque frontière et chaque départ d'image, son âge garde en plus l'avance de lecture `input.pad.read_lead_us` (non mesurée ici) ; (b) une manette **XInput, au repos** : le premier appui attend jusqu'à `input.pad.rest_poll_ms`, **16 ms par défaut** (bornes 1 à 1 000 ms) ; (c) une manette **lue par gilrs** (Windows.Gaming.Input, interrogée toutes les **8 ms**, G2), en jeu comme au repos : jusqu'à 8 ms de plus. **(2) Un appui très bref, contre EX-14** : (a) **XInput** : un appui plus court que l'intervalle entre deux lectures (en jeu, le plus petit du pas et de l'image, 8,3 ms à 120 Hz ; au repos, `input.pad.rest_poll_ms`) est **perdu pour le jeu, compté** (`input.pad_change_unseen`, par le numéro de paquet de l'état, G4 ; §3.9) ; (b) **gilrs** : un appui de moins de 8 ms est **perdu, sans compte** : son fil compare deux lectures de Windows.Gaming.Input par leur heure et n'en tire que les différences (source de `gilrs-core` 0.6.8 lu le 2026-11-30, GI10) ; aucun numéro de changement n'existe pour le compter. **(3) Quelles manettes passent par gilrs** : toute manette que XInput ne voit pas (beaucoup de manettes HID, dont celles des consoles d'un autre constructeur) ; **et toutes les manettes, XInput comprises**, dès qu'une telle manette est branchée, ou quand le retard mesuré de la lecture XInput dépasse la période de gilrs (un seul producteur, §3.9) : les manettes XInput perdent alors aussi leurs appuis brefs, sans compte ; et le fil de gilrs se réveille toutes les 8 ms tant qu'il est lancé (GI10). **Ce que le jeu en sait** : `input.gamepad.status` dit que le repli sert et pourquoi (`no_runtime`, `api_refused`, `wrong_machine`, `load_failed`), et `input.gamepad.path_changed` part au démarrage et à chaque changement | sous Windows seulement, et seulement dans le repli ; les manettes par GameInput, sous Apple (GameController, par gestionnaires) et sous Linux (gilrs, par événements du noyau) ne sont pas touchées ; `input.status` et `input.device.list` disent par manette quel chemin sert ; `input.pad_change_unseen` compte ce que XInput perd ; B6 mesure l'âge réel par genre sur de vrais appareils | **le moteur d'exécution de GameInput présent sur la machine du joueur** : livré avec le jeu (question 9 du §13.4, **tranchée : les deux fichiers livrés par défaut, DEC-273** ; la livraison est faite par l'export Windows de P8, si bien que **l'écart dure au moins tout P2**) ou déjà installé (un développeur le pose lui-même, ci-contre) ; le jeu qui ne veut pas de l'écart choisit `input.gamepad.fallback = block` ; le lot **`entrees-gameinput`** (P2, §14) écrit le chemin et ce choix, et ses essais (`gameinput_brief_press_gives_two_fronts`, `gameinput_age_is_that_of_a_key`) tiennent EX-11 et EX-14 sans exception pour GameInput ; l'écart reste, daté, à cette seule ligne, que §2 (EX-11, EX-14), §3.9 et §3.10 citent |
| **l'heure du système** absente des événements de winit (EX-3 en partie) | l'heure de réception, sur un fil qui ne fait rien d'autre, sous Linux, Android et iOS pour le clavier et la souris | winit quand la demande n° 4562 sera publiée (W7) ; **décidé** : winit gardé, la touche datée à sa réception, l'heure du système là où un chemin natif la donne (question 1 (a) du §13.4, DEC-251) |
| **le stylet** (T-UI-9 en partie) : winit 0.30 ne le porte pas ; le chemin natif de chaque plateforme est écrit (table des chemins, `[pen]`), sans lot en P2 | en P2, un stylet est un toucher ou une souris, sans pression ni inclinaison : une application de dessin ne s'y fait pas ; bloqué faute de lot, pas faute de matériel (DEC-142) | un lot que `interface-de-jeu.md` (P3b) porte (demande au §13.6) ; ou une version de winit qui le porte |
| **la saisie de texte sous iOS et Android** (T-UI-9 en partie) : winit 0.30 ne la porte pas (W5) ; le chemin natif est écrit (`[text]`), sans lot en P2 | un champ de texte de P3b ne se remplit pas sur un téléphone ou une tablette tant que le lot n'est pas fait ; les touches d'un clavier matériel restent lues | un lot que `interface-de-jeu.md` (P3b) porte, avant son premier champ de texte (demande au §13.6) |
| **les réglages d'accessibilité sous Linux et Android** (T-UI-7 en partie) : chemins écrits (`[accessibility]`), sans lot en P2 | les faits `platform.a11y.*` y sont absents, avec leur raison ; les réglages `ui_access.*` partent du défaut déclaré (`reglages.md`) | un lot que `interface-de-jeu.md` (P3b) porte (demande au §13.6) |
| **le remappage de deux joueurs sur un écran partagé** : en P2, aucun module ne crée ni ne lie le profil d'un joueur (`reglages.md` §3.4 : « par le module qui les crée (P2, P7) ») | le jeu solo remappe (la règle du joueur seul, §3.10) ; à plusieurs, `input.row.*` et `input.shape.set` refusent par leur nom (`input.player_has_no_profile`) et chacun joue sur la carte du projet | le module des joueurs de P7 (`mecaniques-de-jeu.md`), qui crée et lie les profils (demande au §13.6, portée par le brief de P7) |
| **l'exemple du brief de P2** (« un rendu bindless minimal, une caméra à late latching ») : **ce n'est plus un écart** (amendement 9) : `exemple-L3` est un critère de la porte de P2, qui l'attend ; l'ancienne ligne (« l'exemple s'arrête à `exemple-L2` si ces lots ne sont pas fusionnés ») était un choix d'agent qu'aucune décision ne couvrait | aucun : `render-graph.md` et `shaders-et-pipelines.md` sont deux des quatre designs du brief de P2, leurs premiers lots font donc partie du chantier ; un retard de ces lots retarde la porte, il ne retire rien | — |
| le presse-papiers (étude de l'interface, P2) | renvoyé à `interface-de-jeu.md` (P3b), où le texte s'édite | P3b |
| le retour de force des manettes | absent de P2, sur toutes les plateformes | P7 (gilrs le porte d'après sa documentation, non relue aujourd'hui ; sous Windows, GameInput le porte, GI9, et son chemin est écrit, FW9, §3.9, amendement 12) |
| XeLL sous Direct3D 12 | bloqué, **pas en P2** (question 4 (a) du §13.4, DEC-251 ; GameInput, qui en faisait partie, est pris en P2 par DEC-268) | une machine Windows de mesure et la lecture de sa licence, puis une question neuve au mainteneur |
| **le chemin GameInput conçu sans être mesuré** (amendement 12 ; DEC-148) : la machine de mesure est un Mac | aucun chiffre sous Windows : ni l'âge, ni les réveils au repos par manette, ni le coût par lecture, ni ce qu'alloue GameInput ; sur le Mac, `tools/check.sh` ne compile que la part sûre (la source GameInput d'essai) : **la frontière de Windows et l'appel réel ne sont compilés et essayés que par la CI de Windows** (`windows-latest`), qui ne tourne qu'aux portes (DEC-089), tant que la bibliothèque standard de la cible Windows n'est pas installée sur la machine (question 10 du §13.4) | une machine Windows de mesure : B6, C-5, C-2 et C-7 avec une manette, par modèle (§12) |
| **DEC-142 (3) pour le code de Windows** (amendement 12, point 18) : « un chemin qui ne s'exécute pas ici est compilé et validé à chaque contrôle » ; la CI ne tourne qu'aux portes (DEC-089) et une branche de lot ne se pousse pas (DEC-085) : **sans la bibliothèque standard des cibles Windows sur la machine, aucun code propre à Windows n'est compilé avant sa fusion dans `develop`** ; ce n'est pas propre à GameInput (`win32-pont-L1`, et hors de ce design les lots `d3d12-*` de `gpu.md`, sont dans le même cas), mais GameInput y ajoute le plus de code non sûr (des tables de fonctions appelées par pointeur) ; **et même avec la bibliothèque standard, le C de l'allocateur empêche de compiler sur le Mac les crates qui le tirent** (point 29) | **si la question 10 est tranchée (a)** : avec la seule bibliothèque standard des cibles Windows, le Mac compile (`cargo check`, `cargo clippy`) pour `x86_64-pc-windows-msvc` et `aarch64-pc-windows-msvc` **la frontière `t3dd_win32_bridge`**, qui ne dépend que de `windows`, à chaque contrôle d'avant fusion (`[à vérifier : non lancé]`) ; **mais pas le code de Windows des crates qui tirent l'allocateur** (`t3dd_input` emploie `t3dd_collections`, qui dépend de `t3dd_alloc`, dont l'allocateur sous Windows, `mimalloc`, est du C compilé par son script de construction) : il demande en plus **un compilateur C pour la cible Windows et les en-têtes du kit de développement de Windows** (amendement 12, point 29), que le Mac n'a pas ; leur source, leur taille et leur licence (celle du kit est de Microsoft) sont à lire, et ce serait une autre question au mainteneur ; une option de l'allocateur par cible, comme le lot `alloc-option-par-cible` le fait pour iOS, le retirerait sans rien télécharger ; **DEC-142 (3) n'est donc tenue sur le Mac que pour la frontière**, jamais pour `t3dd_input` sous Windows tant que l'un des deux n'est pas fait. Rien n'y est lié ni essayé, ce que font la CI de Windows aux portes et une machine Windows. **Si elle est tranchée (b) ou (c)**, ou pour ce que le Mac ne compile pas même avec (a) : le lot fusionne dans `develop` sans avoir été compilé pour Windows, après sa relecture complète, sa conformité et les contrôles du Mac ; la première compilation est celle de la CI de Windows à la porte de P2, que l'agent qui conduit corrige avant de rendre la main (DEC-089) ; attendre la porte sur sa branche ne compilerait rien de plus (la CI ne voit que `main`) ; **DEC-142 (3) n'est alors pas tenue pour ce code** jusqu'à la porte, et le rapport de P2 le dit. **Cette règle de fusion ne vaut ici que pour les lots de ce design** ; pour les autres lots de code de Windows (`d3d12-*` de `gpu.md`), c'est une demande au plan et à `gpu.md` (§13.6, point 29) | la réponse du mainteneur à la question 10 (le (3) de la question) ; la CI de Windows aux portes dans tous les cas |
| **le chemin visionOS** (T-XR-2, MUST ; DEC-184 : « écrit en même temps qu'OpenXR ») est **écrit et bloqué** (amendement 2) : la question 10 de `gpu.md` est tranchée (a), visionOS 2 au plancher (DEC-252) ; ses textures et sa boucle d'images sont dans la frontière Metal de `gpu.md` (F34, lot `metal-pont-xr`) ; la part de ce design est au §3.17 (lot `xr-L2`) ; **comment une application écrite en Rust reçoit la couche n'est pas établi** (C1 à C3) | un casque d'Apple n'affiche rien : `xr.session.create` y rend `xr.blocked { reason: "compositor_layer_not_received" }` ; une décision du mainteneur (DEC-184) n'est tenue qu'en partie, et c'est dit ici | une voie établie pour recevoir la couche (la documentation d'Apple ne donne que la scène SwiftUI ; une voie sans elle n'est pas trouvée, §3.2), puis la lecture de la documentation des services de composition par `metal-pont-xr` (P204 à P206 de `gpu.md`), puis `xr-L2` ; la compilation pour visionOS attend aussi l'installation de sa bibliothèque standard (`gpu.md` §13.1) |
| **une fenêtre sous tvOS et visionOS** (DEC-142 (3) : un chemin écrit est compilé et validé ; DEC-252 ouvre ces systèmes à la couche graphique) : winit 0.30.13 n'y a aucun chemin (W8) ; winit n'y est pas pris et le module `window` y est bloqué par son nom (`module.blocked { capability: "window.system" }` ; amendement 2) | aucune fenêtre sous ces deux systèmes : la surface d'UIKit que `gpu.md` y ouvre n'a pas de vue à laquelle s'attacher ; un hôte y rend hors écran (§3.19) ; l'espace immersif de visionOS ne passe pas par une fenêtre de winit et n'en dépend pas | une version stable de winit qui porte ces systèmes (sa 0.31, en préversion, le fait par le même chemin d'UIKit que sous iOS) : le lot qui la prend ouvre la fenêtre par le même code que sous iOS, et lève aussi l'écart des deux copies des liaisons d'Apple (ligne ci-dessous) |
| deux copies des liaisons d'Apple dans l'arbre (winit sur `objc2` 0.5) | temps de compilation (D14), non mesuré | winit 0.31, sur `objc2` 0.6 d'après sa chaîne (non relue aujourd'hui) |
| le nom du banc : `frame.md` §3.12 écrit `bench/latence-entree`, le brief `bench/latence` | aucun | alignement demandé à `frame.md` (§13.6) |

### 13.2 Risques, et ce qui les lève

| Risque | Ce qui le lève |
|--------|----------------|
| winit alloue sur le fil principal à la réception de certains événements (texte, méthode de saisie) : C-2 les verrait dans sa fenêtre | l'essai C-2 sans saisie de texte ; un essai à part qui mesure et publie ce que winit alloue par genre d'événement ; s'il alloue au repos ou par mouvement de souris, le chemin natif de la souris le contourne |
| le réveil du conducteur par le fil de présentation ajoute sa latence (`frame.md` §3.5 a mesuré la latence p99 d'un réveil sur la machine de mesure : quelques dizaines de microsecondes) | B1 ; la marge du départ tardif l'absorbe ; il est publié dans les marqueurs (départ calculé contre départ réel) |
| le départ tardif fait manquer des images quand la prévision se trompe, ou quand le réveil du fil est en retard | le centile et l'hystérésis sont des réglages, la marge vient du retard **mesuré** du fil, et l'image part au signal quand dormir ne gagne rien (§3.12) ; B1 et B5 les fixent (TM-P2, TM-P3) |
| sous Apple, les prêts de la surface au fil principal coûtent plus qu'un aller-retour (le fil principal pris par un redimensionnement modal) | ils n'arrivent qu'à la création, aux changements de taille ou d'échelle et à la destruction, jamais pour régler le lien (`DisplayLinkControl`, `gpu.md` amendement 3, ligne 1 ; dépendance ferme de `presentation-L2`) ; pendant un prêt, l'image rendue est gardée et présentée au retour (sauf une taille changée sur le chemin `copy`) ; B2 les chiffre |
| `rusty-xinput` ne tient pas à la lecture de son source (chargement de la bibliothèque, marques de sa poignée) | la lecture de XInput revient dans la frontière de Windows, avec son dossier DEC-086 et ses lignes d'audit, sans rien changer d'autre (le chemin, les fils, les réglages restent) |
| (amendement 12) le moteur d'exécution de GameInput manque chez beaucoup de joueurs, ou celui de Windows d'origine ne porte pas l'API v4 (**vraisemblable : pendant tout P2, le repli est le cas général sous Windows**, §13.1) | le livrer avec le jeu (question 9) ; d'ici là le repli sert, dit au jeu ; B6 relève ce que porte le moteur de Windows d'origine sur Windows 10 et 11 |
| (amendement 12) une manette immobile produit des lectures (rapports HID répétés, bruit d'un manche) : au-dessus du plancher de changement, elles font dessiner tout le moteur au repos | le plancher (`input.gamepad.axis_change_floor_permille`, 3 ‰, un plancher de réveil qui ne change jamais la valeur lue ; point 26) le retire pour un bruit sous le plancher, sur tous les producteurs de manettes (§3.9) ; le fil de GameInput se réveille encore à chaque lecture, le seuil de réveil n'étant pas posé par défaut ; relevé par manette sur la CI de Windows, puis C-5 et B6 disent ce qui part à l'image ; au-delà, l'écart du §13.1 (ligne de C-5) |
| (amendement 12, point 11) la poignée du répartiteur reste levée file vide (PW46, non écrit) | gardé : passages vides de suite comptés (retour immédiat ou `Again` ; point 25, qui couvre aussi un `Dispatch` qui dirait toujours « il reste du travail »), poignée déclarée bloquée pour la session, GameInput lu aux visées ; `gameinput_handle_rearms_after_dispatch` relève le vrai comportement sur la CI de Windows |
| (amendement 12) GameInput, sans son aide pour le clavier et la souris, s'inscrit aux entrées brutes du processus et prend l'inscription de la souris et du clavier (M1) | ce design ne lui demande jamais ni clavier ni souris ; l'aide est livrée à côté de lui (GI4) ; le contrôle de PW7 voit la perte et se réinscrit, compté ; essai `gameinput_leaves_raw_input_registration_alone` |
| (amendement 12) l'ordre des méthodes recopié de l'en-tête est faux : un appel à la mauvaise méthode | aucun appel avant la recopie depuis l'en-tête de la version épinglée, relue ligne à ligne ; `gameinput_every_used_method_answers` sur la CI de Windows ; l'interface v4 demandée par son identifiant (GI6) |
| (amendement 12) le fil des entrées brutes reste endormi plus d'une demi-seconde (système chargé) et des lectures quittent l'historique | compté (`input.pad_history_lost`) et resynchronisé avec relâchés synthétiques (§3.9) ; la classe du fil (`task.dedicated_class.peripheral`) se relève si B6 le montre |
| sous AppKit, la vue fille de `gpu.md` couvre la vue de winit : les zones de suivi et le curseur que winit pose sur sa vue pourraient ne plus s'appliquer (non vérifié, `gpu.md` §13.3) | l'essai `metal_child_view_hosts_the_layer_on_winit_view` vérifie clics, curseur et redimensionnement sur la vraie vue ; s'il échoue, ce design dépend de la question 11 de `gpu.md` (§13.4, ci-dessous), sans rien écrire d'autre d'ici là |
| la liaison d'OpenXR, décidée dans les crates-frontière de `gpu.md` (question 8 (a), DEC-251) et écrite par son amendement 7 (F33), reste bloquée carte par carte tant que ses lignes d'audit ne sont pas lues (amendement 2) | le module `xr` est éteint par défaut (DEC-182) et rien d'autre n'en dépend ; `xr-L1` attend `vulkan-pont-xr` et `d3d12-pont-xr`, qui lisent ces lignes et vident la liste du verrou de leur carte (§14) |
| l'inscription des entrées brutes sous Windows entre en conflit avec winit (M1) | contrôle toujours actif et réinscription (PW7) ; essai `raw_registration_recovers_after_takeover` |
| la frontière peut attendre, rarement, dans le `pop` de la file d'injection : deux écrivains en même temps, le premier a réservé sa place sans l'écrire encore, le second a compté la sienne ; l'attente dure le temps que le premier finisse sa copie, sauf s'il est interrompu par le système (amendement 8 point 87) | un seul écrivain n'y mène plus (point 81) ; la lecture qui rend « pas encore » au lieu d'attendre, demandée à `core.md` pour `BoundedQueue`, la lève ; essai `reserved_head_never_spins` |
| le FIFO de Mesa sous Wayland peut bloquer la présentation d'une fenêtre cachée (non vérifié) | l'appel de présentation n'est pas une attente à nous : il est **non borné, compté et dit** (table des attentes, §3.13), sur le seul fil de présentation, sans arrêter un fil de l'image ; les attentes bornées de présentation N − k le font soupçonner (« peut-être occultée ») |
| redimensionnement à la souris sous macOS : la boucle du système est modale | le lien d'affichage dans les modes communs ; images étirées par le système jusqu'à la nouvelle taille (§3.7) |
| ce que montre une fenêtre restée sans surface (perte de la carte, arrêt ou reprise de `present`) sous Windows, Linux et Android n'est pas lu : un fond laissé par le système, ou une image figée | relevé à l'écran par le contrôle complet d'avant fusion du lot qui porte la première fenêtre sur une machine de cette plateforme (`vulkan-L1` avec `presentation-L1` sous Linux et Android, `d3d12-L1` avec `presentation-L1` sous Windows) ; dit au rapport du chantier où cela arrive (§3.7) |
| iOS : du travail de la carte en arrière-plan | aucune soumission tant que la fenêtre est occultée (§3.7) ; lot `fenetre-L2` relit la règle |
| **TM-P1** le défaut de `follow_sim` sur un écran à fréquence variable | *défaut pris en attendant* : `auto` le prend quand l'horloge le permet (`frame.md`) ; *banc* : B7 de `frame.md` et `bench/pacing` ; *règle* : l'erreur d'animation et la latence, la meilleure au-delà du bruit (DEC-130) |
| **TM-P2** la règle d'`auto` pour les images en vol (`auto_budget_permille`, hystérésis) | *défaut* : 900 ‰ et 500 ms ; *banc* : B1 ; *règle* : la latence médiane la plus basse sans hausse des images manquées au-delà du bruit |
| **TM-P3** la marge du départ tardif et la garde d'échéance | *défaut* : la marge, le retard p99 mesuré du réveil du fil (une règle, `auto`) ; la garde, 125 ‰ ; *banc* : B1, B2, B5 ; *règle* : la plus petite marge qui ne fait pas monter les images manquées au-delà du bruit |
| **TM-P4** le verrou par la carte graphique | *défaut* : `submit` ; *banc* : B3, après la lecture des règles ; *règle* : pris s'il retire de la latence au-delà du bruit sans coût GPU au-delà du budget |
| **TM-P5** la marge de la reprise après `gpu.queue_busy` (`xr.busy_retry_margin_permille`, amendement 2) | *défaut pris en attendant* : 500 ‰ de la période d'affichage du runtime (§9) ; *banc* : aucun sur la machine de mesure, qui n'a pas de casque : **conçu sans être mesuré** ; sur un casque ou le runtime de simulation, les images perdues à la borne et la plus longue suite de reprises (`xr.status`) ; *règle* : la plus grande marge qui ne fait perdre aucune image à la borne au-delà du bruit, pour laisser au compositeur du runtime le plus de temps |

### 13.3 Ce qui n'a pas pu être vérifié dans la documentation

- winit : ce que rend `window_handle()` hors du fil principal sous macOS et iOS ; l'absence
  d'accélération du mouvement brut par plateforme ; l'ordre de ses inscriptions aux entrées brutes ;
  la licence de chaque crate de sa chaîne (relevées sur leurs fiches, `cargo deny` au premier lot).
- Apple : la règle de création de la couche hors du fil principal ; ce que devient une image donnée
  par le lien d'affichage et non présentée ; pour le mélange du lien avec une présentation à
  l'heure, la fiche est lue (A6 : une assertion), mais non ce qu'elle tait : une image prise par
  `nextDrawable` sur une couche qui a un lien, et la présentation après une durée minimale (voie
  prudente de `gpu.md` : tout refusé tant qu'un lien sert) ; la base de temps des deux heures que
  rend `link_update` (`gpu.md`, lot `metal-L1`) ; le fil où le système appelle le délégué (P189) ;
  qu'`unpark` n'alloue ni ne verrouille sous Apple (lu dans le code de la bibliothèque standard par
  `gpu.md`, pas un contrat) ; ce que montre la zone d'une fenêtre dont la surface est détruite et
  la fenêtre gardée (§3.7) ; la base de temps des heures de GameController et la file des
  gestionnaires par défaut ; la sûreté des lectures de l'accessibilité, et la règle du retrait d'un
  observateur de notifications ; la notification des options d'affichage de l'accessibilité ;
  quels appels de la couche exigent vraiment le fil principal (`gpu.md`, lot `metal-L1`) ; le reste
  du code de winit 0.30.13 sous macOS, au-delà de `window_delegate.rs` et `view.rs` (qu'aucune autre
  partie ne fasse héberger une couche à la vue de contenu) ; l'effet de la vue fille de `gpu.md` sur
  les zones de suivi et les curseurs que winit pose sur sa vue (son §13.3) ; la clé
  de l'empaquetage qui permet plus de 60 Hz sur un iPhone ; l'exigence du plein écran
  pour l'Adaptive-Sync d'un écran externe (2021) ; la marge EDR sous iOS ; les zones sûres.
- Windows : les règles de `RAWINPUTDEVICE` pour la réception en arrière-plan ; qu'une fenêtre
  **cachée** de niveau supérieur reçoive `WM_DISPLAYCHANGE` et `WM_SETTINGCHANGE` ; l'inscription
  aux avis d'arrivée des appareils sur cette fenêtre ; l'initialisation de WinRT que demande
  `UISettings` ; les marques `Send` et `Sync` des poignées de `windows` 0.62 ; la constante du nombre
  de cases de XInput, le coût d'une case vide et le source de `rusty-xinput` ; l'appel de l'horloge
  du compositeur sans objet ; l'équivalent de `mailbox` du modèle à bascule en fenêtré ; le verrou du
  curseur (winit ne le porterait pas sous Windows) ; ce que montre une fenêtre dont la chaîne
  d'échange est détruite et la fenêtre gardée (§3.7). **GameInput** (amendement 12) : l'ordre des
  méthodes, les identifiants et la forme des structures (dans l'en-tête, PW32, PW41) ; les codes
  d'erreur de la lecture suivante (PW40) ; la base de son horloge (GI7, PW42) ; l'emplacement du
  redistribuable installé (PW29) ; le paramètre de seuil du rappel de lecture en v4 ; si un appareil
  immobile produit des lectures ; ce que le moteur de Windows d'origine porte, par version de
  Windows ; les fils que garde le moteur d'exécution ; **comment la poignée du répartiteur se
  réarme** (PW46) ; **qu'aucun fil du moteur d'exécution n'exécute plus son code après la dernière
  interface rendue** (PW47 ; d'ici là, la bibliothèque n'est jamais déchargée) ; les libellés de
  boutons qu'un appareil annonce ; ce qu'il alloue par lecture ; s'il touche aux
  inscriptions d'entrées brutes sans demande de clavier ni de souris (PW44) ; si l'interface
  d'automatisation de 4.1 sert sans le redistribuable installé ; la synchronisation des entrées
  (« Dynamic Latency Input », page non lue) ; la mention MIT dans l'en-tête même ; la taille du
  paquet et de ses deux fichiers à livrer.
- Linux et Android : les manettes par `android-activity` ; le marquage `Send` du type de boucle
  étrangère de `ndk` ; ce qui arrête les fils de gilrs quand son objet est lâché ; le script de
  construction de `libudev-sys` (liaison au lancement) ; la fréquence variable et la gestion des
  couleurs de chaque compositeur Wayland ; le portail des réglages d'accessibilité ; le chemin de la
  souris capturée sous Android ; ce que montre une fenêtre dont la chaîne d'images est détruite et
  la fenêtre gardée (§3.7).
- OpenXR et visionOS (amendement 2) : les exigences de la création d'une session sont à `gpu.md`
  (P196 à P203, non vérifiées, bloquées carte par carte) ; les marques `Send` des objets de la crate
  `openxr` ne servent plus ici (tout reste sur `t3dd-xr-frame`, PX7) ; ce que le runtime fait d'une
  image commencée et non finie (PX4) ; **comment une application écrite en Rust reçoit la couche des
  services de composition** (C1 à C3) ; la base de temps des heures de la couche contre l'horloge
  monotone du moteur ; ARKit, pour la pose de l'appareil, les mains et le regard sous visionOS ; ce
  que le compositeur d'un runtime garde de sa période avant l'affichage (TM-P5).
- tvOS et visionOS (amendement 2) : le reste du code de winit pour ces systèmes, au-delà de ses
  scripts de construction (W8) ; la disponibilité de chaque message de la frontière d'Apple sur
  chaque système (PA12, lot `apple-pont-L1`).
- Les pilotes de bureau qui portent les extensions de Vulkan du §3.2 : aucune liste lue.

### 13.4 Questions pour le mainteneur

Recommandation en premier ; pour chacune, en une phrase simple, ce que le choix change pour vous.
Huit questions, **toutes tranchées par le mainteneur le 2026-11-29 (DEC-251), toutes par l'option (a)** ;
chaque réponse est écrite sous sa question, et l'amendement 1 (§15) la porte au corps du design.
**Deux questions neuves, 9 et 10** (amendement 12, 2026-11-30) : DEC-268 prend GameInput
dès P2 et veut que la licence et tout téléchargement reviennent au mainteneur avant tout code du lot
`entrees-gameinput`. **La question 9 est tranchée** (2026-11-30, DEC-273 : livrer les deux
fichiers) ; **la question 10 reste ouverte** : elle est posée au départ du lot, avec les tailles.
**Une question neuve, 11, ouverte** (amendement 12, point 30, 2026-11-30) : la bibliothèque de
GameInput jamais déchargée touche une promesse faite à l'utilisateur (DEC-101 : un module éteint ne
coûte rien) ; DEC-233 la laisse au mainteneur.

1. **Quand la bibliothèque des fenêtres ne donne pas l'heure exacte d'une touche, que fait-on ?** Ce
   que ça change pour vous : la précision de la mesure de la latence (C-7), et le travail à écrire.
   (a) **Recommandé** : dater la touche à sa réception, sur un fil qui ne fait rien d'autre (l'écart
   est le délai de réveil de ce fil, que B6 mesurera), prendre l'heure du système là où un chemin natif
   la donne (Windows, Apple), dire dans chaque chiffre quelle heure il porte, et passer à l'heure de
   winit dès qu'une version la publie ; aucun lot de plus. (b) Écrire nos propres couches de fenêtres
   sur chaque système pour avoir l'heure du système partout : plusieurs lots de frontière de plus,
   beaucoup de code non sûr à relire. (c) Attendre une version de winit qui la donne avant de
   publier C-7 : C-7 attend une bibliothèque dont la date n'est pas connue.
   **Réponse du mainteneur (2026-11-29, DEC-251)** : (a), winit gardé (le mainteneur a demandé ce qu'est winit et s'il y a mieux ; la comparaison du §10 lui a été dite), la touche datée à sa réception, l'heure du système là où un chemin natif la donne ; portée au corps par l'amendement 1.
2. **Le module des outils de faible latence des fabricants (Reflex, Anti-Lag 2) est-il pris par
   défaut, et que choisit-il ?** Ce que ça change pour vous : un joueur équipé d'une carte de ces
   fabricants profite tout de suite de leur outil, contre un module de plus dans le jeu livré.
   (a) **Recommandé** : pris par défaut pour l'hôte « jeu » ; il prend l'outil du fabricant quand le
   pilote l'offre (extensions de Vulkan) ou que sa bibliothèque, livrée avec le pilote, a sa licence
   lue (Direct3D 12) ; notre pilote de rythme sinon ; B1 les compare dès qu'une machine Windows
   existe ; il faut alors amender la table de `core.md` (§13.6). (b) Pris par défaut, mais notre
   pilote de rythme toujours, jusqu'à ce que B1 montre l'outil du fabricant meilleur. (c) Non pris :
   l'auteur le prend.
   **Réponse du mainteneur (2026-11-29, DEC-251)** : (a), `vendor_latency` pris par défaut pour l'hôte « jeu » ; l'outil du fabricant quand le pilote l'offre, notre pilote de rythme sinon ; portée au corps par l'amendement 1.
3. **Quel seuil pour C-7, la latence de l'entrée à l'écran ?** La règle 05 demande seulement de la
   mesurer et la publier ; `frame.md` proposait « plus faible que le moteur étudié », ce qui ne se
   mesure pas sans capteur (DEC-157). Ce que ça change pour vous : un chiffre qui fait échouer un
   chantier, ou un chiffre qu'on suit. (a) **Recommandé** : un seuil en périodes d'écran T, sur la
   machine de mesure, caméra, une image en vol, à la cadence de l'écran : **médiane au plus 1,5 T et
   p99 au plus 2,5 T**, avec la borne calculée du moteur étudié publiée à côté, dite calculée.
   **D'où viennent ces nombres** : une entrée arrive à un instant quelconque entre deux lectures du
   début de l'image, donc attend en moyenne ½ T et au plus T ; du début de l'image à l'affichage, le
   départ tardif vise moins d'une période avec une image en vol (§3.12, « Le retard par défaut ») :
   au plus T. La médiane est donc au plus ½ T + T = 1,5 T. Le p99 : au plus T + T = 2 T pour les
   images qui tiennent leur échéance (le centile de la prévision, `present.predict.quantile_permille`,
   vise au plus une image manquée sur cent), plus ½ T de marge pour ce qui n'est pas dans ce calcul
   et n'est pas mesuré (le réveil du fil qui reçoit, le compositeur), soit 2,5 T ; B1 et C-7
   remplaceront cette demi-période par une mesure. (b) Publier seulement, sans seuil (la règle 05
   telle qu'elle est). (c) Prendre un capteur pour comparer vraiment : contraire à DEC-157.
   **Réponse du mainteneur (2026-11-29, DEC-251)** : (a), médiane au plus 1,5 T et p99 au plus 2,5 T, la borne calculée du moteur étudié publiée à côté ; portée au corps par l'amendement 1.
4. **Les bibliothèques des fabricants livrées avec le jeu, et non avec le pilote (XeLL d'Intel, le
   redistribuable GameInput de Microsoft) : les prend-on ?** DEC-156 ne parle que de celles du
   pilote. Ce que ça change pour vous : sous Windows, l'outil d'Intel, l'heure exacte des entrées de
   GameInput, et **plus aucun réveil au repos pour les manettes** (GameInput donne des avis, là où
   XInput oblige à lire toutes les `input.pad.rest_poll_ms` tant qu'une manette est branchée, §6),
   contre des fichiers de tiers à livrer et leurs licences à lire. (a) **Recommandé** : pas en P2 ; on
   rouvre la question quand une machine Windows de mesure existe et que leurs licences sont lues.
   (b) Lire leurs licences maintenant et les charger au lancement s'ils sont présents. (c) Jamais.
   **Réponse du mainteneur (2026-11-29, DEC-251)** : (a), XeLL et GameInput pas en P2 ; portée au corps par l'amendement 1.
   **Pour GameInput, remplacée le 2026-11-30 par DEC-268** : GameInput dès P2, portée au corps par
   l'amendement 12 ; XeLL reste hors de P2.
5. **Sous Linux, gilrs lie la bibliothèque `libudev` du système, qui est sous LGPL : l'admet-on ?**
   Elle est **liée au lancement** (le programme ne démarre pas sans elle), à la différence du
   chargeur de Vulkan, chargé à la demande ; `deny.toml` ne la voit pas, parce qu'elle n'est pas une
   crate. Ce que ça change pour vous : les manettes sous Linux tout de suite, contre une bibliothèque
   LGPL du système dans le processus. (a) **Recommandé** : l'admettre comme une bibliothèque du
   système, et l'écrire dans le rapport ; DEC-061 vise les crates que nous livrons ; coût : rien de
   plus à écrire. (b) Écrire notre propre lecture des manettes sous Linux, en Rust sûr, sur la crate
   `evdev` (L1, Apache-2.0 OR MIT) et l'observation du dossier des appareils par `rustix` (déjà dans
   le dépôt) : un lot de plus (de l'ordre de celui de gilrs), sans `libudev`, et le fil des manettes
   s'arrête alors sans réveil au repos (§6) ; mais la base de correspondances des manettes de gilrs
   serait à reprendre ou à refaire. (c) Garder gilrs en le liant à `libudev-zero` (L2, sous ISC), un
   remplaçant sans démon : aucun code à nous, mais une bibliothèque que l'auteur dit incomplète, que
   le joueur doit avoir sur sa machine, et dont le comportement avec gilrs n'est pas lu. (d) Pas de
   manettes par gilrs sous Linux.
   **Réponse du mainteneur (2026-11-29, DEC-251)** : (a), `libudev` admise comme une bibliothèque du système, dite au rapport de P2 ; portée au corps par l'amendement 1.
6. **La caméra relue par la carte graphique au moment où elle dessine (part de la technique T-LAT-3,
   obligatoire) n'est pas prise tant que ses règles ne sont pas lues : accepte-t-on cet écart pour la
   porte de P2 ?** Ce que ça change pour vous : la caméra garde la latence de l'intervalle entre
   l'envoi et le dessin (non mesuré), contre une porte de P2 qui
   attend la lecture de ces règles pour les trois API. (a) **Recommandé** : accepter l'écart ; la
   caméra est relue juste avant l'envoi (ce qui retire déjà le temps de préparation de l'image), et le
   lot `presentation-L4` lit les règles et allume le chemin s'il gagne (B3). (b) Faire de cette
   lecture une condition de la porte de P2.
   **Réponse du mainteneur (2026-11-29, DEC-251)** : (a), l'écart accepté pour la porte de P2 ; portée au corps par l'amendement 1.
7. **Les quatre crates-frontière de ce design partent-elles avant la porte de P1, comme celles de
   `gpu.md` (DEC-242) ?** DEC-242 ne vise que les trois de `gpu.md` ; d'ici votre réponse, **aucun lot
   de ce design ne part avant la porte de P1** (§14). Ce que ça change pour vous : rien sur la
   première fenêtre (aucune de ces crates n'est sur son chemin, §14), contre des chemins natifs prêts
   plus tôt. Pour chacune :

   | Crate-frontière | Ce qu'elle emploie de P1 | Ce que cela avance | Ce que cela coûte |
   |-----------------|--------------------------|--------------------|-------------------|
   | `t3dd_win32_bridge` | **rien** (elle ne dépend que de `windows`) | les entrées brutes, la fenêtre cachée, l'horloge du compositeur essayées en CI de Windows plus tôt ; rien de visible sur la machine de mesure | une place des deux de DEC-242, prise aux crates de `gpu.md` qui, elles, sont sur le chemin de la première fenêtre (`metal-pont-L1` est en cours, cinq lots suivent) ; une relecture complète et une conformité de plus |
   | `t3dd_apple_bridge` | **rien** (`objc2-game-controller`, `objc2-foundation`) | GameController et les avis des écrans sur la machine de mesure, donc B6 plus tôt | idem, et c'est la seule que la machine de mesure exécute |
   | `t3dd_android_bridge` | **rien** (`ndk`) | le chorégraphe compilé en CI plus tôt ; rien d'exécuté (aucun appareil) | idem, sans rien de mesurable |
   | `t3dd_openxr_bridge` | **rien** (`openxr`) | rien : elle est bloquée par la question 8 et par PX2 | — |

   (a) **Recommandé** : ne pas étendre DEC-242 ; elles attendent la porte de P1, et les deux places
   restent aux crates de `gpu.md`, qui avancent la première fenêtre. (b) Étendre à
   `t3dd_apple_bridge` seule, sur les deux mêmes places, **après** les six lots des crates de
   `gpu.md`. (c) Étendre aux trois premières, après les crates de `gpu.md` ; jamais à
   `t3dd_openxr_bridge` avant la question 8.
   **Réponse du mainteneur (2026-11-29, DEC-251)** : (a), DEC-242 n'est pas étendue : les quatre crates-frontière attendent la porte de P1 ; portée au corps par l'amendement 1.
8. **Les poignées natives de la carte graphique pour un casque (OpenXR) : comment les donner ?**
   `gpu.md` vous a rendu cette demande (son amendement 1, ligne 19), parce qu'elle touche sa règle
   « aucun objet natif ne sort de la frontière ». Le module `xr` est éteint par défaut (DEC-182) et
   rien d'autre n'en dépend ; `openxr-pont-L1` et `xr-L1` attendent la réponse. Ce que ça change
   pour vous : la sûreté de ce qui touche à la carte graphique, contre le travail des crates de
   `gpu.md`. (a) **Recommandé** : la liaison d'OpenXR se fait **dans les crates-frontière de
   `gpu.md`** (seulement Vulkan et Direct3D 12 : OpenXR ne sert pas sous Apple) ; la règle de `gpu.md`
   tient, la vie de l'appareil et celle de la session sont auditées au même endroit, et
   `t3dd_openxr_bridge` ne garde que le chargeur, l'instance et la boucle d'images ; coût : OpenXR
   entre dans deux crates de `gpu.md`, avec leurs lignes d'audit. (b) Les poignées sortent de `gpu.md`
   comme de simples valeurs, avec un porteur compté qui retarde la destruction de l'appareil ; seule
   `t3dd_openxr_bridge` les emploie, avec son dossier DEC-086 ; coût : la règle de `gpu.md` a une
   exception, et deux crates doivent tenir ensemble la vie d'un même appareil. (c) Ne pas trancher
   avant le chantier qui allume `xr` : rien n'est écrit pour lui d'ici là.
   **Réponse du mainteneur (2026-11-29, DEC-251)** : (a), la liaison d'OpenXR dans les crates-frontière de Vulkan et de Direct3D 12 de `gpu.md` ; portée au corps par l'amendement 1.
9. **(Amendement 12 ; réécrite après la troisième conformité, point 19 ; tranchée le 2026-11-30, DEC-273, ci-dessous.) Livre-t-on avec
   chaque jeu Windows les fichiers de Microsoft qui font marcher GameInput ?**

   **De quoi il s'agit.** GameInput, que vous avez choisi pour les manettes (DEC-268), est un
   programme de Microsoft qui doit être présent sur l'ordinateur du joueur. Windows en contient une
   version d'origine, mais elle est probablement trop ancienne pour ce dont nous avons besoin (à
   vérifier sur un vrai PC Windows). Microsoft propose donc de **livrer sa version avec le jeu**.

   **Deux fichiers, et non un.** Quand vous avez choisi GameInput, on vous a parlé d'« un fichier à
   livrer » : c'est en réalité **deux fichiers**, posés à côté du jeu, ou bien un installateur de
   Microsoft. Le rôle de chacun :
   - le premier (`GameInputRedist.dll`) est GameInput lui-même : c'est lui qui lit les manettes ;
   - le second (`GameInputRawInputProxy.exe`) est un petit programme d'aide qui sert seulement au
     clavier et à la souris. Nous ne demandons jamais le clavier ni la souris à GameInput (le moteur
     les lit lui-même). Il ne sert donc ici qu'à une chose : sans lui, GameInput pourrait lire le
     clavier et la souris à l'intérieur du jeu et « voler » au moteur son propre accès à la souris.
     Le moteur sait le voir et le reprendre, en le comptant, mais ce n'est pas vérifié sur un vrai PC.

   **Ce que dit la licence de Microsoft, en mots simples** (lue le 2026-11-30) : on peut copier ces
   fichiers avec un jeu, gratuitement, à condition que le jeu fasse bien plus que les transporter ;
   que la licence du jeu protège ces fichiers au moins autant (pas de démontage, pas de diffusion
   seuls) ; que l'auteur du jeu défende Microsoft si quelqu'un l'attaque à cause du jeu ; qu'il
   n'emploie pas les marques de Microsoft ; et qu'il ne mette pas ces fichiers sous une licence qui
   obligerait à publier leur code. Ces fichiers peuvent envoyer des données d'usage à Microsoft, et
   la version installée se met à jour seule. **Cette licence n'est pas dans notre liste des licences
   admises** (ce n'est ni MIT ni Apache) ; ce n'est pas non plus le cas de `libudev`, admise en
   novembre pour Linux : `libudev` était déjà sur la machine du joueur, nous ne la livrions pas ; ici,
   c'est nous qui livrerions les fichiers de Microsoft. D'où la question.

   **Ce qui ne dépend pas de votre réponse.** Les fichiers ne peuvent être livrés que par l'export
   des jeux pour Windows, qui s'écrit en P8. **Pendant tout P2, quelle que soit la réponse, aucun jeu
   ne les livre** : sur la plupart des PC Windows, les manettes passeront donc par l'ancien chemin
   (XInput et gilrs), avec ses défauts (au repos, jusqu'à 16 ms avant le premier appui ; un appui de
   moins de 8 ms perdu sur certaines manettes ; §13.1), sauf sur un PC où quelqu'un a installé
   GameInput à la main. Le moteur est écrit pour marcher dans tous les cas : un réglage du projet
   dira si l'export livre les fichiers, et son défaut suivra votre réponse.

   **Les choix.**
   (a) **Recommandé** : admettre cette licence pour ces deux fichiers seulement, et que l'export pour
   Windows (P8) les pose à côté de chaque jeu, avec la licence de Microsoft jointe et un avertissement
   à l'auteur du jeu ; un réglage du projet permet de ne pas les livrer. *Coût* : deux fichiers de
   Microsoft par jeu (taille à lire) et une clause à mettre dans la licence du jeu. *Ce que la copie
   posée à côté du jeu fait moins bien que l'installateur* (Microsoft le dit) : le service de Windows
   ne gère pas le passage d'une fenêtre à l'autre pour elle, et elle ne lit pas les manettes quand le
   jeu est en arrière-plan ; pour nous, cela ne change rien (le moteur applique sa propre règle quand
   le jeu perd la main, et ne demande jamais la lecture en arrière-plan). Le moteur ne compile aucun
   code de Microsoft.
   (b) Admettre la licence, mais ne rien livrer par défaut : l'auteur coche lui-même « livrer
   GameInput » à l'export. *Coût* : sans ce geste, la plupart des joueurs Windows gardent l'ancien
   chemin, avec ses défauts, après P2 aussi.
   (c) Livrer plutôt l'installateur de Microsoft dans l'installateur du jeu (la voie que Microsoft
   préfère). *Coût* : il faut un installateur qui demande les droits d'administrateur ; un jeu livré
   en simple dossier ne le peut pas.
   (d) Livrer seulement le premier fichier (GameInput lui-même), sans le programme d'aide. *Coût* :
   un fichier de moins, mais le risque du « vol » de l'accès à la souris décrit plus haut, non vérifié
   sur un vrai PC ; Microsoft les livre ensemble ; non recommandé.
   (e) Refuser la licence : GameInput seulement là où il est déjà installé, l'ancien chemin partout
   ailleurs. *Coût* : l'écart du §13.1 reste pour la plupart des joueurs, pour toujours.

   **Réponse du mainteneur (2026-11-30, vers 15 h 30, par questionnaire ; DEC-273) : « Livrer les
   deux fichiers »** (l'option (a)) : « L'export Windows pose les deux fichiers de Microsoft à côté
   du jeu, avec leur licence, et prévient l'auteur du jeu ; un réglage du projet permet de les
   retirer. GameInput sert alors sur toutes les machines. Coût : une licence de Microsoft dans chaque
   jeu Windows, et des données d'usage possibles vers Microsoft. » **Portée au corps par l'amendement
   12, point 22** : la licence de Microsoft est admise pour ces deux fichiers seulement (ni crate, ni
   code compilé) ; le réglage du projet de l'export vaut « livrés » par défaut ; l'auteur est prévenu
   à l'export (§13.6) ; **l'écart du repli reste dit tel quel pour tout P2** (§13.1), parce que
   l'export Windows qui pose les fichiers n'arrive qu'en P8.
10. **(Amendement 12, ouverte, posée au départ du lot `entrees-gameinput` avec les tailles ; réécrite après la troisième conformité, point 19.) Peut-on
    télécharger ce qu'il faut pour écrire et vérifier le code de GameInput ?**

    **De quoi il s'agit.** Pour parler à GameInput, le moteur doit appeler ses fonctions dans un ordre
    exact, que seul un fichier de Microsoft (sous licence MIT, libre) décrit : les pages web ne le
    donnent pas, et une erreur d'ordre ferait planter le jeu sous Windows. Rien n'est encore sur la
    machine. Il faudrait trois choses :
    1. **le paquet de Microsoft qui contient ce fichier** : le paquet `Microsoft.GameInput`, version
       4.1.315, pris sur NuGet (le site de paquets de Microsoft, https://www.nuget.org/packages/Microsoft.GameInput),
       téléchargé une fois, hors du dépôt, jamais enregistré dans le projet ; on y lit ce fichier et
       la règle de choix de GameInput, on recopie dans notre code ce qu'il faut (avec la mention de sa
       licence MIT), puis **le paquet est effacé de la machine** (la règle « rien ne traîne », DEC-131) ;
    2. **le même paquet, récupéré par la CI de Windows** (le serveur qui vérifie le code aux fins de
       chantier) depuis le même site, avec son empreinte (une somme qui prouve que le fichier n'a pas
       changé), pour essayer le code avec le vrai GameInput ;
    3. **sur votre Mac, de quoi compiler pour Windows** : la bibliothèque standard de Rust pour les PC
       Intel et AMD (`x86_64-pc-windows-msvc`) et pour les PC à puce ARM (`aarch64-pc-windows-msvc`),
       installée par l'outil d'installation de Rust déjà sur la machine (`rustup`), comme celle
       d'iPhone l'a été (DEC-252) ; elle permet de **vérifier que la partie de Windows qui parle au
       système se compile avant chaque fusion** ; il ne s'y lancerait pas (un Mac ne lance pas un
       programme Windows). **Ce qu'elle ne suffit pas à compiler** : le code de Windows des parties
       qui emploient notre gestionnaire de mémoire, dont celle des manettes, parce que ce
       gestionnaire contient du C qui demande, pour Windows, **un compilateur C et le kit de
       développement de Windows** (de Microsoft, sous sa licence) : deux téléchargements de plus,
       qui ne vous sont pas demandés ici ; une autre voie, sans téléchargement, est un réglage du
       gestionnaire de mémoire par plateforme, comme celui qui se prépare pour l'iPhone.

    **Ce que ça change pour vous.** Une règle du projet (DEC-142) veut que tout le code d'une
    plateforme qu'on n'a pas sous la main soit au moins compilé à chaque vérification. La CI ne tourne
    qu'en fin de chantier. **Sans le (3), aucun code propre à Windows n'est compilé avant d'entrer dans
    le projet** : il y entre sans avoir jamais été compilé, et une erreur ne se voit qu'en fin de
    chantier ; c'est vrai de GameInput comme des autres parties de Windows déjà prévues. La règle
    DEC-142 n'est alors pas tenue pour tout le code de Windows, et le rapport le dira.

    **Les choix.**
    (a) **Recommandé** : les trois. *Coût* : un paquet (effacé après lecture) et deux bibliothèques
    standard sur le Mac (tailles à lire avant de télécharger, et dites), une étape de plus à la CI ;
    DEC-142 est tenue pour la compilation **de la seule partie qui parle à Windows** ; celle des
    manettes reste compilée seulement en fin de chantier, tant que le réglage du gestionnaire de
    mémoire par plateforme n'est pas fait (rien n'est essayé avant la fin de chantier et un vrai PC).
    (b) Le paquet et la CI seulement, rien sur le Mac. *Coût* : le code de Windows entre dans le projet
    sans avoir été compilé ; la première compilation est celle de la fin de chantier ; DEC-142 n'est pas
    tenue pour tout le code de Windows.
    (c) Rien : écrire les appels d'après les pages web seules. *Coût* : un ordre de fonctions deviné,
    une erreur qui ne se verrait qu'en plantage sur un PC Windows ; et DEC-142 non tenue, comme en (b) ;
    non recommandé.
    Sans changement : `rusty-xinput` 1.3.0, pour le repli, est déjà prévu au téléchargement par
    `entrees-L4` (`P2-lots.md`).
11. **(Amendement 12, point 30 ; ouverte.) Sous Windows, quand un jeu éteint la lecture des
    manettes pendant qu'il tourne, le morceau de Microsoft qui lit les manettes reste en mémoire
    jusqu'à la fermeture du jeu : l'accepte-t-on ?**

    **Ce que ça change pour vous.** Vous avez demandé qu'une fonction éteinte ne coûte plus rien ;
    sous Windows, dans ce seul cas (les entrées allumées, puis éteintes en cours de partie), ce
    morceau de Microsoft resterait chargé, avec peut-être quelques tâches de fond à lui, jusqu'à la
    fermeture du jeu.

    **Pourquoi.** Microsoft n'écrit nulle part qu'on peut retirer ce morceau sans risque une fois
    qu'on a fini de s'en servir : s'il avait encore une tâche en cours, le retirer ferait planter le
    jeu. Un jeu qui n'allume jamais les manettes ne le charge pas du tout, sur aucune plateforme.
    Pour la même raison, une version de ce morceau qui a refusé de servir reste aussi chargée, à
    côté de celle qui sert.

    **Les choix.**
    (a) **Recommandé** : l'accepter, jusqu'à ce que Microsoft écrive qu'on peut le retirer sans
    risque ; alors un changement du design le retirera. *Coût* : un peu de mémoire (taille à mesurer
    sur un PC Windows) et peut-être quelques tâches de fond, seulement dans ce cas ; aucun risque de
    plantage ; c'est dit au rapport du chantier.
    (b) Ne charger ce morceau qu'au branchement de la première manette. *Coût* : rien n'est chargé
    sans manette, mais une manette Xbox branchée pourrait ne jamais être vue (le moteur ne reçoit
    pas toujours l'avis de son arrivée) ; et le problème reste dès qu'une manette a été branchée.
    (c) Sous Windows, une fois ce morceau chargé, ne permettre d'éteindre la lecture des manettes
    qu'au prochain démarrage du jeu. *Coût* : une possibilité retirée sous Windows seulement, alors
    que les plateformes doivent être traitées de la même façon.

    Cette question vous est posée avec la question 10, au départ du lot `entrees-gameinput`, avant
    tout code ; le lot ne fusionne pas avant votre réponse.

12. **(Amendement 14 ; ouverte.) Sous Windows et sous Linux, qui dessine les trois boutons d'une
    fenêtre (fermer, réduire, agrandir) dans notre en-tête ?**

    **Ce que vous verrez.** Vous avez demandé que chaque fenêtre de l'éditeur ait notre en-tête, sans
    la barre de titre du système, avec les boutons du système dedans. Sur Mac, c'est possible tel
    quel : le système dessine ses trois boutons ronds dans notre en-tête. Sous Windows, le système ne
    sait dessiner ses boutons que dans sa propre barre de titre : dans notre en-tête, il faut les
    dessiner nous-mêmes, mais on peut les **déclarer** à Windows, si bien qu'ils se comportent comme
    les siens (le survol du bouton « agrandir » montre le menu de Windows 11 qui range les fenêtres en
    deux ou trois colonnes, ce que le moteur de référence n'obtient pas). Sous Linux, c'est pareil
    en pire : sans la barre du bureau, il n'existe plus aucun bouton du système.

    **Les choix.**
    (a) **Recommandé** : sous Windows et Linux, nous dessinons les boutons **à l'image de ceux du
    système de la machine** (sous Windows, ses icônes et ses tailles ; sous Linux, l'ordre et la
    place que règle le bureau, par exemple à gauche ou à droite), et le système les connaît : tirer
    l'en-tête, les bords, le double clic, le menu de la fenêtre restent ceux du système. *Ce que cela
    change pour vous* : les fenêtres ressemblent à celles des autres programmes de chaque système ;
    un peu de travail de plus par système.
    (b) Nous dessinons les boutons **à l'image de l'éditeur web** sur Windows et Linux (les mêmes
    partout), le système les connaissant de même. *Ce que cela change* : la même apparence partout,
    mais des boutons qui ne ressemblent pas à ceux de Windows.
    (c) Sous Linux seulement, garder la barre de titre du bureau là où il en donne une (certains
    bureaux, pas GNOME), avec notre en-tête dessous. *Ce que cela change* : moins de travail, mais
    deux bandes en haut de chaque fenêtre, contre votre demande d'un en-tête unique.

13. **(Amendement 14 ; ouverte.) Sous Windows et sous Linux, où va le menu de l'application
    (Fichier, Édition, Fenêtre…) maintenant que l'en-tête est le nôtre ?**

    **Pourquoi la question.** Vous avez demandé un menu du système (pas un menu dessiné) et un
    en-tête à nous. Sur Mac, les deux vont ensemble : le menu est dans la barre tout en haut de
    l'écran. Sous Windows, la barre de menus du système vit **sous la barre de titre du système** ;
    en retirant celle-ci, elle perd sa place : on ne peut la garder qu'**au-dessus** de notre en-tête.
    Sous Linux, il n'y a de barre de menus du système que sur certains bureaux (KDE), en haut de
    l'écran comme sur Mac.

    **Les choix.**
    (a) **Recommandé** : les mots « Fichier », « Édition »… sont posés dans notre en-tête, comme
    dans l'éditeur web, et chacun ouvre **le menu déroulant du système** juste dessous (sous Linux,
    où ce menu n'existe pas, notre menu dans une petite fenêtre à part) ; sur KDE, la barre du haut de
    l'écran en plus. *Ce que cela change pour vous* : la même place que dans l'éditeur web ; les
    listes sont celles du système ; seuls les mots du haut sont dessinés par nous.
    (b) Un seul bouton « menu » dans notre en-tête, qui ouvre le menu du système avec tous les menus
    dedans. *Ce que cela change* : un en-tête plus dépouillé, un clic de plus pour tout.
    (c) La barre de menus du système de Windows, posée par Windows **au-dessus** de notre en-tête ;
    sous Linux, la barre du haut de l'écran là où le bureau en a une, rien ailleurs. *Ce que cela
    change* : tout est au système, mais deux bandes en haut des fenêtres sous Windows, et aucun menu
    sur une partie des bureaux Linux.

14. **(Amendement 14 ; ouverte.) Les bulles d'aide (le petit texte qui apparaît quand la souris
    s'arrête sur un bouton) : celles du système ou les nôtres ?**

    **Pourquoi la question.** Votre règle prend au système ce qu'il sait faire. Windows et Mac ont
    des bulles, mais **en texte simple** ; Linux n'en a pas. Les bulles de l'éditeur web sont plus
    riches (le nom, une phrase d'explication, le raccourci clavier).

    **Les choix.**
    (a) **Recommandé** : les nôtres, avec l'apparence de l'éditeur web, chacune dans une petite
    fenêtre du système à part (jamais dessinée dans la fenêtre), la même sur les trois systèmes.
    *Ce que cela change pour vous* : les bulles riches que vous connaissez, partout.
    (b) Celles du système sous Windows et Mac (texte simple), les nôtres sous Linux. *Ce que cela
    change* : plus « système », mais moins d'information dans la bulle, et deux apparences selon la
    machine.

15. **(Amendement 14 ; ouverte.) Les notifications du système (par exemple « l'import est fini »
    quand vous êtes dans un autre programme) : que faire quand le système les refuse ?**

    **Pourquoi la question.** Sur Mac, une notification n'est acceptée que d'une **application
    rangée en paquet**, avec son nom et sa signature ; un programme lancé tel quel pendant le
    développement est refusé. Sous Windows, le programme doit s'être fait connaître une fois de
    Windows (une inscription dans vos réglages d'utilisateur). Et sur toute machine, la personne
    peut les avoir coupées.

    **Les choix.**
    (a) **Recommandé** : pendant le développement, le moteur range lui-même l'éditeur dans un petit
    paquet pour cette machine (Mac) et fait son inscription (Windows) ; quand le système refuse
    quand même, l'éditeur le dit dans sa ligne d'état et son journal, **sans jamais dessiner une
    fausse notification**. *Ce que cela change pour vous* : des notifications du système dès le
    développement ; un dossier de plus à côté du programme sur Mac, une ligne de plus dans les
    réglages de Windows.
    (b) Pas de paquet ni d'inscription pendant le développement : les notifications ne marchent que
    dans un éditeur installé ; ailleurs, le message va à la ligne d'état. *Ce que cela change* : rien
    de plus sur la machine, mais pas de notification à l'essai.
    (c) Quand le système refuse, une notification **dessinée par nous** dans une petite fenêtre à
    part. *Ce que cela change* : toujours un message visible, mais une imitation que votre règle
    écarte.

16. **(Amendement 14 ; ouverte.) Sous Linux, avec un bureau récent (Wayland, celui de GNOME et de
    KDE aujourd'hui), comment ouvrir les listes déroulantes et les petites fenêtres par-dessus ?**

    **Pourquoi la question.** Ce type de bureau ne laisse pas un programme placer lui-même une
    fenêtre à un endroit de l'écran : une liste déroulante doit être déclarée « attachée » à sa
    fenêtre, et la bibliothèque de fenêtres que nous employons ne sait pas encore le faire. L'ancien
    système d'affichage de Linux, toujours présent à côté, le permet.

    **Les choix.**
    (a) **Recommandé** : sous Linux, l'**éditeur** passe par l'ancien système d'affichage (il est
    fourni avec ces bureaux), où tout marche comme sous Windows ; **un jeu** garde le système récent.
    *Ce que cela change pour vous* : un éditeur complet sous Linux tout de suite ; sur un écran réglé
    à une échelle comme 125 %, l'éditeur peut paraître un peu flou.
    (b) Écrire nous-mêmes le morceau qui parle au système récent pour ces fenêtres. *Ce que cela
    change* : un éditeur net partout, mais du code délicat de plus (une petite part non vérifiée par
    le compilateur, dans une pièce à part), et des listes sans tout le comportement du système.
    (c) Attendre que la bibliothèque de fenêtres sache le faire ; d'ici là, sous ce bureau, les listes
    déroulantes ne s'ouvrent pas et l'éditeur le dit. *Ce que cela change* : rien à écrire, mais un
    éditeur incomplet sous Linux pour un temps inconnu.

17. **(Amendement 14 ; ouverte.) Peut-on télécharger les morceaux de code dont ces fenêtres ont
    besoin ?**

    **Ce dont il s'agit.** Des bibliothèques libres, toutes sous des licences que vous admettez déjà
    (MIT ou Apache), pour parler au système : `muda` (les menus) et `rfd` (les alertes et les boîtes
    « ouvrir / enregistrer »), **déjà sur la machine** ; `objc2-user-notifications` (les notifications
    du Mac, environ 12 Ko), `windows-registry` (l'inscription sous Windows, environ 14 Ko), `drag`
    (glisser un fichier de l'éditeur vers le bureau, environ 50 Ko), et pour Linux `zbus` (environ
    550 Ko, plus ce qu'il tire) et `ashpd` (environ 136 Ko), qui ne servent que sous Linux.

    **Les choix.**
    (a) **Recommandé** : oui, au départ de chaque lot qui en a besoin, chacun contrôlé (licence de
    toute la chaîne) avant d'entrer. *Ce que cela change pour vous* : les fenêtres du système sur les
    trois systèmes.
    (b) Seulement ce qui sert au Mac pour l'instant (`objc2-user-notifications`, `drag`), Windows et
    Linux plus tard. *Ce que cela change* : moins de téléchargement aujourd'hui ; Windows et Linux
    attendent.
    (c) Rien pour l'instant. *Ce que cela change* : seuls les menus, les alertes et les boîtes de
    fichiers, déjà sur la machine, sont possibles.

18. **(Amendement 14 ; ouverte.) Ces fenêtres du système passent-elles devant le reste, comme la
    première fenêtre ?**

    **Pourquoi la question.** Aujourd'hui, seuls les travaux qui mènent à la première fenêtre
    passent avant la fin du premier chantier. Ceux de cet amendement (l'en-tête à nous, les listes
    dans de vraies fenêtres, le menu du clic droit du système, les alertes, les notifications)
    attendraient la fin de ce chantier, comme le reste de ce design.

    **Les choix.**
    (a) **Recommandé** : ils passent juste après la première fenêtre, avant le reste du deuxième
    chantier, sans rien interrompre de ce qui tourne déjà. *Ce que cela change pour vous* : l'aperçu
    de l'éditeur gagne ses vraies fenêtres plus tôt ; le reste du deuxième chantier recule d'autant.
    (b) Ils attendent la fin du premier chantier, dans l'ordre normal. *Ce que cela change* : rien ne
    bouge dans le plan ; l'aperçu garde ses manques plus longtemps.

**Les questions de `gpu.md` dont ce design dépend** (posées par son amendement 2 ; **tranchées par
le mainteneur le 2026-11-29, DEC-252, toutes par l'option (a)**, et portées à `gpu.md` par son
amendement 7 ; ce design s'y accorde par son amendement 2) :
- **question 10** (tvOS et visionOS) : **tvOS 18 et visionOS 2 entrent au plancher** des systèmes
  d'Apple. Ce design y prend le chemin d'iOS (§3.5), sauf la fenêtre, que winit 0.30.13 n'y porte
  pas (W8, écart au §13.1) ; la voie du casque d'Apple a ainsi une couche graphique où s'ouvrir
  (§3.17, « Le casque d'Apple ») ; sa question 8 (le casque) est tranchée de son côté (DEC-251) ;
- **question 11** (une vue qui héberge déjà une couche) : la limite est acceptée (§3.6) ; rien ne
  change ici ;
- **question 12** (une ressource neuve qui montre une image neutre pendant une image) : le délai
  d'une image est gardé ; ce design n'en dépend que par la demande d'image qui suit (§3.12, règle
  de regroupement).

### 13.5 Questions pour le lecteur de specs

1. `presentation-et-latence.md` CL-1 et LAT-F3 : une observation de l'application lancée (DEC-068)
   confirmerait-elle l'âge d'une à deux images du clavier sous macOS ? La comparaison de C-7 et
   l'essai `input_age_same_for_every_kind` s'y adossent.
2. Le nombre d'images de la couche Metal que demande le moteur étudié, et s'il change avec la
   synchronisation (la même que la question 3 de `gpu.md` §13.5) : il fixe la borne calculée publiée
   à côté de C-7.

### 13.6 Ce que ce design demande aux autres designs

**`gpu.md`** (`VALIDÉ`, DEC-241). **Les dix demandes du premier brouillon sont traitées** : les
neuf premières sont acceptées par son amendement 1 (lignes 10 à 18 : `GpuSurface` est `Send` et
les appels de la couche d'Apple prennent `MainThreadToken` ; le lien d'affichage et son puits ;
DXGI ; Vulkan ; `present` à une heure et son ticket ; F31 étendue, sommeil refusé sur un worker ;
la réécriture avant la soumission et la boîte aux lettres ; `CommandTape` est `Send` ; les
`DisplayKey` des adaptateurs) ; la dixième (les poignées natives pour OpenXR), **rendue au
mainteneur** (ligne 19), est tranchée par la question 8 (a) du §13.4 (DEC-251) : ci-dessous.
**L'amendement 2** ne demande à ce design que de faire tourner l'essai de la vue fille sur la vue
de winit (son §13.2) : c'est `metal_child_view_hosts_the_layer_on_winit_view`, au lot
`presentation-L1`, fichier `crates/t3dd_present/tests/winit_child_view.rs` (§14). **L'amendement 3** (2026-11-28, DEC-247) **tient la dernière demande de ce design** : régler le
lien d'affichage sans prêter la surface (`GpuSurface::display_link` rend un `DisplayLinkControl`,
avec `set_paused`, `set_latency`, `set_rate_range`, sur le fil principal ; codes
`gpu.surface.link_ended` et `gpu.surface.link_out_of_bounds` ; constante `APPLE_LINK_LATENCY_FRAMES`),
écrite au §3.6 et au §3.12. Il demande en retour à ce design de régler le lien par ce contrôle et
de détruire la surface d'une fenêtre sur le fil principal (§3.6, table « Qui crée, recrée et détruit
la surface ») : c'est fait. **L'amendement 4** (2026-11-28, DEC-248, commit `5ea76bcc`) tient les
deux demandes que la troisième conformité de ce design a trouvées : (ligne 1) le lien **réveille le
fil de présentation** à chaque mise à jour, par un `DisplayLinkSink { wake: std::thread::Thread }`
donné à `display_link`, et ce fil lit l'image et ses deux heures par `GpuSurface::link_update()`
(`LinkUpdate`), sous l'entrelacement écrit par `gpu.md` et tenu ici (§3.6) ; (ligne 2) **aucune
présentation à une heure tant qu'un lien sert la surface**, gardée par la frontière (`present`
refuse avant l'appel natif, `gpu.surface.target_time_with_link`, l'image tenue ; P158 ; source A6),
et ce que ce design fait d'un refus (§3.13). Leurs lots : la seconde partie de `metal-pont-L1`
(le délégué, `link_update`, le refus), `gpu-L4` (les types publics), `metal-L1` (le branchement) ;
dépendances fermes de `presentation-L2` (§14), qui seul pose le lien (`display_link` et son
puits ; `presentation-L1` n'en pose aucun). Ce que ce texte suppose du lien, de son réveil, de ses
heures, de ses réglages, de l'heure visée et de la destruction de la surface est écrit dans `gpu.md`
sous ces noms. **Tenue autrement par `gpu.md`, amendement 5, ligne 6 (P194)** : l'arrêt de `gpu` n'attend pas les surfaces ; le cœur natif de l'appareil est possédé ensemble par l'appareil et ses surfaces vivantes ; après F3, la fin d'une surface rend directement si l'attente a été atteinte, sinon tout est gardé ; rien ne change après une perte. L'amendement 5 demande en retour à ce design (ligne 13) le cas « garde des images présentées contre sans garde » sous Metal dans `bench/pacing` : il est au §12, lot `bancs-L1`. **La demande née de la réponse 8** (DEC-251, amendement 1) **est servie par l'amendement 7 de
`gpu.md`** (commit `235df3ed`) et ses retouches (commits `15d7e818`, `e458f819`) : la session d'un
casque dans ses frontières de Vulkan et de Direct3D 12 (F33, `create_xr_session` et `xr_adapter` de
la réalisation, sous l'option Cargo `xr` que seule `t3dd_xr` active), `XrSessionParts` (l'enveloppe
`XrSession`, l'attente `openxr::FrameWaiter`, le flot `XrFrameGate`, la surface du runtime),
l'ordre de destruction, le verrou carte par carte (`xr_audit_gate`, `gpu.path_blocked { capability:
"xr_session" }`), l'essai `xr_session_refused_until_audited` ; et, par analogie, le casque d'Apple
dans sa frontière Metal (F34, `CompositorFrameGate`, lot `metal-pont-xr`). Ce design les prend sous
ces noms (amendement 2 : §3.6, §3.17, §9, §10, §14), et répond à ce que `gpu.md` lui demande en
retour : la marge de la reprise est `xr.busy_retry_margin_permille`, ses comptes sont dans
`xr.status` et `LostReason::RuntimeQueueBusy` ; `create_xr_session` est appelée sur `t3dd-xr-frame` ;
le chemin visionOS est au §3.17. **Trois demandes neuves de l'amendement 2**, textes proposés dans
le compte rendu de l'architecte, à verser par l'agent qui conduit (DEC-233) :
1. **précision** : FX4 de `t3dd_openxr_bridge` garde l'attente d'image et ne reçoit plus le flot,
   mais **n'appelle pas `XrFrameGate`** : une crate-frontière n'emploie aucune crate du moteur
   (§10) ; c'est `t3dd_xr` qui commence et finit l'image sur `XrFrameGate` (le §13.6 de `gpu.md`
   écrit « FX4 … appelle `XrFrameGate` ») ;
2. **la couche reçue** (F34, P204) : la couche que donne la scène (§3.17) va tout droit à la
   frontière Metal, qui l'enveloppe et la tient (`CompositorRenderer`) ; aucune crate de ce design
   ne tient son pointeur ; `t3dd_gpu_metal`, sous son option `xr`, offre un appel sûr qui rend la
   couche reçue enveloppée, ou rien ; le point d'entrée qui la reçoit est dans `t3dd_metal_bridge`
   et sa forme suit la voie que le mainteneur retiendra pour la scène (non établie, §13.1) ; ce
   qu'il faut pour passer la couche du fil principal, où la scène la donne, à `t3dd-xr-frame`, est
   une ligne d'audit de `gpu.md` ;
3. **la pose de l'appareil sous visionOS** : Apple la veut posée sur chaque image comme un objet
   d'ARKit prédit pour l'heure de présentation (C2) ; cet objet reste dans la frontière Metal, qui
   le prend d'ARKit et le pose sur l'image par `CompositorFrameGate`, et rend à ce design la pose
   en nombres avec les vues ; ses lignes d'audit et la liaison d'ARKit sont à `gpu.md`, au lot
   `metal-pont-xr`.

**`frame.md`** (`VALIDÉ` ; amendements demandés, à faire par l'agent qui conduit, DEC-233) :

1. **Un point d'accroche au tout début du nœud 1**, avant l'étape (a′) : `BoundarySampler::sample`,
   appelé pour la seule piste des entrées, absent sans le module `input` (un test de pointeur nul),
   qui écrit les actions du pas par le puits typé demandé à `commandes.md` ; et, dans `t3dd_frame`,
   les types `InputSinceBoundary` et `LateInputValue` du §4 (`t3dd_frame` est en couche 1 et ne peut
   pas nommer un type de `t3dd_input` ; une valeur tardive est nommée par le `CommandId` de
   `commandes.md`, aucun identifiant de plus). **Lot qui le code** : `frame-accroche-entrees`
   (`docs/plan/P2-lots.md`, demandes 1, 2 et 4 de ce paragraphe), un lot de `frame.md` en P2, après
   la validation de ce design et la porte de P1 ; avant `frame-presentation-tardive`, `entrees-L2`
   et les lots de ce design qui lisent les entrées tardives (§14).
2. **Un marqueur de plus**, `PacingMarker::InputSample`, posé par l'échantillonneur (T-LAT-13 : les
   outils des fabricants le demandent) ; codé par le même lot, `frame-accroche-entrees`.
3. Aligner le nom du banc de C-7 sur le brief : `bench/latence`.
4. **Écrire au §3.5 le choix de ce design**, que `frame.md` laissait ouvert : le conducteur passe sur
   un fil dédié dès que le module `window` est présent, et reste sur le fil principal sans lui ; sans
   cette ligne, `frame.md` resterait faux sur un hôte avec fenêtre.
5. **La route de la demande d'image du système** (§3.12) : **tenue** par l'amendement 13 de
   `frame.md`, point 91 (`ImageRequests`, `ImageRequestHandle::request(stage: OutputId)` et
   `request_all()`, `FrameConductor::image_requests`, `OutputStage::system_image_requested`, au plus
   une image par étage entre deux images, une lecture atomique par cycle), lot `frame-demande-image`,
   fusionné avant `gpu-L3` et avant `presentation-L1`. Ce design l'emploie sous ces noms.
6. **`LatePresentation`** ne sert pas « tel quel » : `frame.md` amendement 13, point 95 (f), le sort
   de `frame-L4` et le fait écrire **en P2**, avec `InputSinceBoundary`, par le lot
   `frame-presentation-tardive` (`crates/t3dd_frame/src/publish/**`), qui attend
   `frame-accroche-entrees` ; ce design le prend sous la signature de `frame.md` §4
   (`present(&self, last, inputs: &InputSinceBoundary, target_display)`), sans rien y ajouter, et
   ses lots qui le lisent (`exemple-L2`, `presentation-L4`) en dépendent (§14).
7. Rien d'autre : `PresentationClock` sert tel quel ; `OutputStage` sert tel qu'il est codé
   (amendements 8 et 9), plus `system_image_requested` (point 5). Le texte des points 1 à 4 reste à
   écrire à `frame.md` par l'agent qui conduit (`P2-lots.md` : « leur texte entre à `frame.md` par
   un amendement à la validation de `presentation.md` »).

**`commandes.md`** (`VALIDÉ`) : **un puits typé des actions de jeu** (`PlayActionSink`, §4) que le
nœud 1 tend à l'échantillonneur : chaque action est une commande `play = input` déjà déclarée, avec
l'un des quatre genres de valeur d'entrée (`InputPress`, `InputScalar`, `InputPlanar`,
`InputMotion`) ; l'estampille est posée comme à la porte (joueur de la source, source de
l'appareil, numéro par source, origine `local`, pas courant) ; les contrôles de l'étape (a′)
s'appliquent tels quels ; aucune lecture de JSON. Le défaut de `command.play.max_per_tick` doit
couvrir les fronts d'un pas (à relire avec ce design : un appui et une relâche par élément et par
pas, par joueur, plus les gestes à durée échus). Le catalogue des commandes `play = input`, gelé au
démarrage, se lit par le module `input` (`input.command.list`, `input.map.max_commands`).

**`core.md`** (`VALIDÉ`) : (1) **la remise du fil principal** : quand le module `window` est présent,
la façade crée le conducteur sur un fil dédié et donne le fil principal à `WindowPump::run` ; sans
lui, rien ne change ; **qui la code** : l'amendement est écrit par l'agent qui conduit (DEC-233),
puis codé dans `t3dd_engine` par `core-L7b` (« le reste de la façade », qui crée le conducteur et
son attache) s'il n'est pas encore fusionné quand l'amendement l'est, sinon par un lot de P2 que
l'agent qui conduit ajoute à `P2-lots.md` (nom proposé : `facade-fil-principal`) ; c'est une
étape du chemin du premier résultat visible (§14) ; (2) **un type commun `DisplayKey`** dans
`t3dd_base` ; (3) la table des modules (§3.2) nomme `window`, `input`, `present` sur les lignes
existantes, et ajoute `vendor_latency` **pris par défaut pour l'hôte « jeu »** (question 2 (a), DEC-251 : sa ligne passe de la table des modules au choix à celle des modules pris par défaut) ; `xr` reste dans la table des modules au choix (éteint, DEC-182) ; (4) **dans
l'amendement « réouverture en cascade »** que `gpu.md` demande déjà (son §13.6, avant `gpu-L8`), et
que l'agent qui conduit écrira, ce que ce design en attend : **le fil** : ses arrêts et ses
allumages tournent au nœud S3 du lot de service, sur les workers de frame, comme tout `stop` et tout
`install` (`core.md` l. 1100-1116, l. 2572), posés par la commande interne du module `gpu` depuis son
fil de veille et appliqués à la frontière ; **jamais sur le fil principal** ni sur le fil de veille ;
**sans attente** : chaque étape tient dans la part de S3 (l. 1133-1136), `present` rend la main sans
attendre ses surfaces (§3.7), et la seule attente permise reste celle de F3, bornée par
`gpu.device.close_wait_ms`, qui ne joue pas après une perte ; **l'ordre** : les arrêts dans l'ordre
inverse du tri (`present`, `vendor_latency` et `xr` avant `gpu`), puis les allumages dans l'ordre du
tri (`gpu` d'abord, puis `present` et ceux qui le requièrent) ; `window` et `input`, qui ne requièrent
pas `gpu`, ne s'arrêtent pas ; une étape qui atteint la part de S3 reprend au service suivant, comme
`core.md` le fait déjà (l. 3328) ; un événement par étape. Lot : celui qui code l'amendement, avant
`gpu-L8` et donc avant l'essai `device_loss_keeps_windows_and_recreates_surfaces` (`presentation-L2`).

**`reglages.md`** (`VALIDÉ`) : les faits `display.count`, `display.max_refresh_hz`,
`display.any_hdr`, `display.any_variable_refresh` (la famille `display.*` est déjà nommée au
§3.6) ; le module `window` est l'auteur des faits `platform.a11y.*` que `reglages.md` définit déjà
(§3.4, §3.19) ; **un seul fait de plus** dans cette famille, `platform.a11y.screen_reader` (un
lecteur d'écran est actif). Les lignes et profils propres à un joueur sont des listes bornées de
textes de portée `user` (`SettingList<SettingText>`), adressées par profil, un type que
`reglages.md` admet déjà : rien d'autre n'est demandé. **Le lien d'un profil à un joueur** est au
module des joueurs de P7 (« par le module qui les crée (P2, P7) », `reglages.md` §3.4) : la ligne
est à porter dans le brief de P7 par l'agent qui conduit ; d'ici là, la règle du joueur seul du
§3.10.

**`docs/regles/05-criteres-chiffres.md`** (réponse 3, DEC-251) : la ligne de C-7 prend son seuil,
médiane au plus 1,5 T et p99 au plus 2,5 T (T la période de l'écran), dans les conditions du §12 ;
le texte proposé est dans le compte rendu de l'architecte, à verser par l'agent qui conduit.

**Les designs qui ne sont pas encore écrits.** Une demande à un design qui n'existe pas encore
n'est gardée nulle part d'elle-même : chacune ci-dessous est **à porter par l'agent qui conduit**
dans `docs/plan/P2-lots.md` (rubrique « Reste à écrire par l'agent qui conduit »), pour P2, ou dans
le brief du chantier du design (`docs/plan/P3b-premier-editeur.md`, `docs/plan/P3c-image-complete.md`), avant que ce design
s'écrive ; le compte rendu de l'architecte les lui remet, ligne par ligne.

| Design | Chantier | Ce qui lui est demandé | Qui le porte jusque-là |
|--------|----------|------------------------|------------------------|
| `render-graph.md` | P2 | nommer le bloc de la caméra **par son adresse** dans l'anneau d'envoi, jamais par une copie faite à l'enregistrement (§3.11, chemin `submit`, le défaut du verrou de la caméra) ; poser dans le graphe de l'image le nœud du verrou juste avant `SubmitTask` et le nœud de l'avis juste après ; la marge de bord de la reprojection agrandit l'image rendue | une ligne de `P2-lots.md`, avant le premier lot de `render-graph.md` |
| `renderer.md` | P2 | lire la caméra par cette adresse, dans toute passe qui la lit | idem, avant le premier lot de `renderer.md` |
| `shaders-et-pipelines.md` | P2 | compiler au chargement les variantes de la passe finale (une par profil de sortie) et le noyau du verrou par la carte graphique (C-3) | idem |
| `image-finale.md` | P3c | remplir le contrat de la passe finale (§3.13) | le brief de P3c |
| le design de l'export et de l'empaquetage Windows (amendement 12) | P8 | **selon la réponse à la question 9 du §13.4 (DEC-273, 2026-11-30 : livrer les deux fichiers)** : poser `GameInputRedist.dll` et `GameInputRawInputProxy.exe` de l'architecture du jeu à côté de son exécutable (jamais ceux d'une autre architecture, GI4), avec **la licence de Microsoft jointe** dans le dossier livré ; **un réglage du projet de l'export qui dit si les deux fichiers sont livrés, défaut « livrés »** (le retirer fait servir le repli sur les machines sans le redistribuable, §13.1, et l'export le redit) ; **prévenir l'auteur du jeu** : à chaque export Windows qui livre les fichiers, le résultat de la commande d'export (terminal, MCP, UTCP) et le panneau d'export de l'éditeur portent un avis nommé, qui dit que deux fichiers de Microsoft sont joints sous la licence de Microsoft, ce qu'elle demande à la licence du jeu (une protection de ces fichiers au moins égale, ni démontage ni diffusion seuls, la garantie due à Microsoft, ni ses marques), que ces fichiers peuvent envoyer des données d'usage à Microsoft, et comment les retirer (le réglage) ; la page du manuel d'export (en anglais, `docs/manual/`) dit la même chose et renvoie au texte de la licence ; la page `docs/manual/gamepads.md` d'`entrees-gameinput` le dit déjà pour P2 (ci-dessous) ; le moteur, lui, tient sans rien supposer : il prend ce qu'il trouve sur la machine (§3.9) ; la version du paquet épinglée et son empreinte | ce design (§10, ligne du moteur d'exécution de GameInput) et DEC-273 |
| le plan (`docs/plan/P2-lots.md`, règles de lancement) et `gpu.md` (lots `d3d12-*`) (amendement 12, point 29) | P2 | **la règle de fusion du code propre à Windows**, que ce design n'écrit que pour ses lots (§13.1, ligne « DEC-142 (3) pour le code de Windows ») : tant que le Mac ne compile pas ce code, il fusionne après sa relecture, sa conformité et les contrôles du Mac, et la CI de Windows le compile à la porte ; le rapport dit que DEC-142 (3) n'est pas tenue pour lui jusque-là ; et, pour les crates qui tirent l'allocateur, ce que demande leur compilation pour Windows sur le Mac (un compilateur C et le kit de Windows, ou une option de l'allocateur par cible, sur le modèle d'`alloc-option-par-cible`) | l'agent qui conduit (le plan) ; l'architecte de `gpu.md` |
| `mecaniques-de-jeu.md` | P7 | créer le profil d'un joueur et le lier à lui (`setting.user.create` et le lien que `reglages.md` §3.4 confie « au module qui les crée ») ; d'ici là, la règle du joueur seul du §3.10 | le brief de P7 (`docs/plan/P7-code-de-jeu.md`) |
| `interface-de-jeu.md` | P3b | le presse-papiers ; l'allumage de la saisie de texte par champ ; la lecture des faits `platform.a11y.*` et de la zone sûre ; **l'écran de calibration du blanc de papier** (DEC-158, T-LAT-12), qui écrit `present.hdr.paper_white_nits` ; le menu de remappage (sur `input.command.list`, `input.row.*`, `input.shape.set`, `input.element.wait`) ; **trois lots écrits ici et sans lot en P2** : le stylet, la saisie de texte sous iOS et Android, l'accessibilité sous Linux et Android (table des chemins, §13.1) | le brief de P3b |

**`core.md`**, trois demandes de plus (amendement 8 points 87, 89 et 93) : (5) `BoundedQueue` : une lecture qui ne tourne jamais en attente, qui rend la valeur prête en tête, ou rien si la tête est vide ou réservée et pas encore écrite (la frontière des entrées peut sinon attendre, rarement, quand deux écrivains injectent en même temps) ; (6) `PrepareContext::offer_taken(name) -> bool` : vrai quand un module présent déclare prendre cette offre (l'anneau de la fenêtre ne s'ouvre alors que si un module le prend) ; (7) l'hôte des modules garde entière l'erreur d'une préparation refusée, son code, son message (texte fixe et arguments) et son champ, telle que le module l'a rendue, sans la recopier en argument d'un message à lui (un argument se coupe à 47 octets), et la rend dans `module.start_failed`, le changement enregistré, `module.stopped` et `module.status`, en plus de `module.step_failed`. Lots : ceux de `core.md` qui les donnent ; d'ici là rien ne change dans `t3dd_input`.

**`ordonnanceur.md`** : les fils se déclarent (§3.6). Une demande (amendement 8 point 101) : chaque raison statique d'une erreur de `t3dd_tasks` qu'un appelant met en argument de message (`ThreadSpawnFailed::reason`) tient en 47 octets, vérifié par un essai de `t3dd_tasks` (celle du fournisseur sans fil en fait 50) ; et le refus d'un travail des commandes (`job.rs`, `refusal`) écrit sa cause dans son texte fixe, selon la variante, au lieu de mettre le texte de l'erreur en argument, la règle du point 93.

## 14. Découpage en lots

**Quand un lot peut partir (DEC-240, DEC-242).** DEC-242 ne laisse partir avant la porte de P1 que
le code des crates-frontière **de `gpu.md`**. **Aucun lot de ce design ne part avant la porte de
P1** : ni ses modules, ni ses exemples, ni ses bancs, ni ses quatre crates-frontière. **Décidé**
(question 7 (a) du §13.4, DEC-251) : DEC-242 n'est pas étendue, les quatre crates-frontière de ce
design attendent la porte de P1, et les deux places de DEC-242 restent aux crates de `gpu.md`. Après la porte de P1, un lot part quand ce qu'il emploie est
fusionné dans `develop` et que la conduite du chantier le permet (`P2-lots.md`).

**Ce que les lots emploient de P1** (le détail, crate par crate, se relit au lancement de chaque lot
contre `develop`, comme `gpu.md` §14 le fait) :

| Lots | Ce qu'ils emploient de P1 |
|------|---------------------------|
| `win32-pont-L1`, `apple-pont-L1`, `android-pont-L1`, `openxr-pont-L1` | **rien** : elles ne dépendent que de `windows`, `objc2-*`, `ndk`, `openxr` |
| `entrees-L1` à `entrees-L4`, `entrees-gameinput` (amendement 12) | `t3dd_module` (déclaration, préparation, installation, arrêt, état « bloqué ») ; `t3dd_command` (commandes, `play = input`, le puits typé demandé au §13.6) ; `t3dd_settings` (réglages, réglages à clé, portée `user`) ; `t3dd_collections` (`SpscRing`, `BoundedQueue`) ; `t3dd_ecs` (la ressource d'état du module, dans le monde de la piste principale) ; `t3dd_tasks` (`spawn_dedicated`, `DedicatedRole::Peripheral`, `CoreOccupancy::Sleeping`) ; de `t3dd_frame`, le point d'accroche, `InputSinceBoundary`, `LateInputValue` et `PacingMarker::InputSample` (§13.6, demandes 1 et 2), qui **ne sont pas de P1** : le lot `frame-accroche-entrees` de P2 les code |
| `fenetre-L1`, `fenetre-L2` | les mêmes, plus `AttachedRole::Main` d'`ordonnanceur.md` et la remise du fil principal de la façade (`core.md`, §13.6) |
| `presentation-L1` à `presentation-L5`, `basse-latence-L1`, `xr-L1`, `xr-L2` | les mêmes, plus `t3dd_frame` (`OutputStage`, `PresentationClock`, `WakeHandle`) et les lots de `gpu.md` nommés ligne par ligne ; `LatePresentation` **n'est pas de P1** : il s'écrit en P2 par `frame-presentation-tardive`, après `frame-accroche-entrees` (`frame.md` amendement 13, point 95 (f)), et chaque lot qui le lit le nomme à sa ligne |
| `exemple-L1` à `exemple-L3`, `bancs-L1` à `bancs-L3` | la façade (`t3dd_engine`) et les lots de ce design qu'ils nomment |

**Règle de partage des fichiers** (la même que `gpu.md` §14). Deux lots ne possèdent jamais le même
fichier. **Seules exceptions**, faites dans l'ordre des dépendances, chacune d'**une ligne** par lot,
dans un fichier que possède le premier lot de sa crate (ou de son exemple, ou de son banc) :
- une ligne `mod` dans `src/lib.rs` (ou `src/main.rs` pour l'exemple et les bancs) ;
- une ligne `mod` dans chacun des fichiers de rangement : `src/settings/mod.rs`,
  `src/commands/mod.rs`, pour `t3dd_present` `src/source/mod.rs`, et pour `t3dd_input`
  `src/native/mod.rs` (créé par `entrees-L2`, le premier lot qui y range un fichier,
  `pad_path.rs` ; `entrees-gameinput` et `entrees-L4` y ajoutent leurs lignes ; amendement 12,
  points 20 et 27) ;
- une ligne dans `crates/t3dd_input/src/native/windows.rs` (à `entrees-L4`) : celle qui ouvre la
  session GameInput et la passe à la boucle de FW2, écrite par `entrees-gameinput`, qui attend
  `entrees-L4` pour ce seul branchement (amendement 12, point 27) ;
- une ligne d'enregistrement (ses commandes, ses réglages) dans `src/module.rs` ;
- dans le `Cargo.toml` d'une crate, **les lignes de dépendance et d'options qu'un lot emploie**,
  ajoutées par le premier lot qui les emploie (un manifeste grandit avec le code qui s'en sert,
  DEC-234) : `entrees-L4`, qui fusionne le premier (point 27), ajoute à
  `crates/t3dd_input/Cargo.toml` (à `entrees-L1`) la table des dépendances propres à Windows et,
  dedans, `t3dd_win32_bridge` (pour FW2) et `rusty-xinput` ; `entrees-gameinput` emploie la même
  ligne de `t3dd_win32_bridge` (pour `PadSink`) sans rien y ajouter ; `entrees-gameinput` ajoute à la liste des options de
  `windows` de `crates/t3dd_win32_bridge/Cargo.toml` (à `win32-pont-L1`) les deux options que lit
  son chargeur (les versions de fichier, `Win32_Storage_FileSystem` ; le dossier du système,
  `Win32_System_SystemInformation`), sans toucher aux autres (amendement 12, point 20) ;
- la ligne de sommaire d'une page neuve du manuel, dans `docs/manual/README.md`, **écrite par
  l'agent qui conduit** à la fusion du lot (comme `core.md` le fait), jamais par le lot ;
- pour la partie présentation de `bench/scene-immobile-gpu` (banc de `gpu.md`), une ligne `mod`
  dans le fichier du lot de `gpu.md` qui possède ce banc.
Chaque lot qui **crée une crate** ajoute en plus sa ligne dans `tools/crates.tsv` (DEC-226 ;
`t3dd_platform`, `t3dd_input`, `t3dd_present` y sont déjà), la crate aux membres et aux dépendances
du workspace dans le `Cargo.toml` racine, et la carte régénérée `docs/architecture/crates.md`
(produite par `dev.crate_map.generate`). Les réglages d'un lot vivent dans un fichier à lui
(`src/settings/<lot>.rs`). **Les bancs** sont écrits par un agent de mesures (rôle `mesures`), code
et fiche, dans les lots `bancs-L*`, qui possèdent leurs dossiers.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `entrees-L1` anneaux et appareils | module `input` (déclaration, `prepare`, `install`, `stop`), `InputRecord`, anneaux par producteur, file d'injection, `InputStateBoard` (sommes à `MOTION_SUM_SCALE`, lectures bornées, case d'un appareil injecté par opérations à plusieurs écrivains), table des appareils et leur cycle de vie, injection par commande, `InputProducer`, jeu d'essais de conformité des producteurs ; commandes `input.status`, `input.device.list`, `input.device.get`, `input.state.get`, `input.event.simulate` | `crates/t3dd_input/{Cargo.toml,src/lib.rs,src/module.rs,src/record.rs,src/ring.rs,src/board.rs,src/devices.rs,src/inject.rs,src/producer.rs,src/conformance.rs,src/settings/{mod,base}.rs,src/commands/{mod,status,inject}.rs}` | la porte de P1 et ce que la table ci-dessus nomme ; pour déclarer sa ressource, le second temps de `core-L6` (`core.md` amendement 25 point 194) ; pour son troisième temps, `modules-garde` (point 65) ; et `core-L7b` ne fusionne dans `develop` qu'après la déclaration de sa ressource (point 67) | `input_off_costs_nothing` (sans gilrs), `device_slot_reused_with_new_generation`, `ring_overflow_resyncs_held_buttons`, `stamp_rejected_on_skew`, `board_read_is_bounded`, `input_path_allocates_nothing`, `input_conformance` ; `tools/check.sh` |
| `fenetre-L1` boucle et fenêtres | module `window`, `WindowPump`, `WindowBackend`, `PumpHost`, `NativeWindows`, `DisplaySource` et leur réalisation par winit (boucle sur le fil principal, réveil, file des demandes, anneau des avis), `WindowClient`, table et cycle de vie des fenêtres (visibilité, réduction, agrandissement, focus, attention), `WindowKeepAlive` et l'ordre de destruction, arrêt et sortie de la boucle (iOS compris), écrans par winit, relecture aux événements et au réveil, faits `display.*`, événements de winit écrits dans les anneaux de `t3dd_input` (sauf les genres que le mot « servis en natif » donne à un autre producteur, §3.9), perte du focus, les demandes d'image du système de la fenêtre (`request(stage)`), curseur, jeu d'essais de conformité de la boucle ; commandes `window.*` | `crates/t3dd_platform/{Cargo.toml,src/lib.rs,src/module.rs,src/pump.rs,src/backend.rs,src/winit_backend.rs,src/client.rs,src/window.rs,src/keepalive.rs,src/display.rs,src/translate.rs,src/facts.rs,src/cursor.rs,src/conformance.rs,src/settings/{mod,base}.rs,src/commands/{mod,window,display}.rs}` | `entrees-L1` ; l'amendement « remise du fil principal » de `core.md`, **codé** dans la façade (§13.6) | `window_off_costs_nothing`, `window_off_in_operation_costs_one_parked_thread`, `stale_window_handle_refused`, `window_native_destroyed_on_main_thread`, `shutdown_releases_surfaces_before_windows`, `window_visibility_requests_reach_the_system`, `focus_loss_releases_held_keys`, `cursor_recenter_never_jumps`, `pump_runs_no_engine_task`, `display_rate_read_not_assumed`, `display_list_read_is_bounded`, `window_conformance` |
| `presentation-L1` fil de présentation | module `present`, `PresentThread` et sa boucle, possession de la `GpuSurface`, prêt de la surface au fil principal sous Apple (`SurfaceLoan` : création, recréation en deux temps, destruction sans retour, son mot d'état et ses échanges, dont « orpheline »), le fil principal qui applique les prêts (`handoff.rs`, où `presentation-L2` inscrit le lien par une ligne de `src/module.rs` ; ce lot ne pose aucun lien), les quatre fins de la surface qui gardent la fenêtre (perte de la carte, arrêt et rechargement de `present` sans attente dans le lot de service, fin du fil sur une erreur ou une panique, prêt en cours compris, et son garde), la règle « jamais deux surfaces sur une fenêtre », la reprise d'une sortie en échec (`present.output.failure_policy`, `present.output.max_restarts`, `present.output.healthy_run_ms`, la commande `present.output.restart` et son `reason`, les événements `present.output_failed` et `present.output_restarted`), §3.7, le nombre d'images de la couche sous Metal (`present.layer_images`, §3.5 ligne `[in_flight]`), `PresentStage` (`OutputStage`), borne des images en vol par `completed`, `arm_wake` **et les avis en attente**, source de rythme de repli (minuteur), modes de base, comptes, nœud de l'avis après `SubmitTask` (posé par `PresentStage` lui-même dans le graphe minimal de l'image, celui d'`exemple-L1` : la copie, `SubmitTask`, l'avis, tant que `render-graph.md` n'a pas de lot ; ensuite `render-graph.md` le pose, §13.6), le prêt qui garde l'image rendue, `system_image_requested` ; commandes `present.status`, `present.path.list`, `present.output.list`, `present.output.reread`, `present.output.restart` | `crates/t3dd_present/{Cargo.toml,src/lib.rs,src/module.rs,src/thread.rs,src/stage.rs,src/in_flight.rs,src/loan.rs,src/counters.rs,src/handoff.rs,src/restart.rs,src/source/{mod,timer}.rs,src/settings/{mod,base}.rs,src/commands/{mod,status}.rs,tests/winit_child_view.rs}` | `fenetre-L1` ; de `gpu.md` : `gpu-L4`, `metal-L1` (dont la destruction de la surface sur le fil principal, amendement 3, ligne 7 ; le lien n'est pas de ce lot) ; de `frame.md` : `frame-demande-image` (son amendement 13, point 91) | `present_off_costs_nothing`, `every_present_wait_is_bounded`, `lost_image_is_counted_with_reason`, `no_wait_on_frame_threads_for_present`, `present_loop_allocates_nothing`, `resize_never_waits_for_gpu_idle`, `notice_ring_never_fills_when_present_thread_lags`, `apple_surface_loan_round_trip`, `surface_loan_keeps_the_rendered_image`, `apple_surface_destroyed_on_main_thread`, `metal_child_view_hosts_the_layer_on_winit_view` (machine de mesure ; demande de `gpu.md` §13.2 ; sauté, et dit, sur une machine sans écran ni carte, §12), `present_stop_keeps_windows`, `present_reload_recreates_surfaces_in_kept_windows`, `failed_present_thread_hands_its_surface_to_the_main_thread`, `restart_never_makes_two_surfaces_on_one_window`, `failed_output_restarts_a_bounded_number_of_times`, `stale_layer_image_is_replaced_once` |
| `exemple-L1` **le premier résultat visible** | `examples/p2-fenetre` : une fenêtre, la mire de `p2-image-d-essai` présentée par `copy`, pilotable par commandes, lançable sans fenêtre | `examples/p2-fenetre/{Cargo.toml,src/main.rs}` | `presentation-L1` | **la mire dans une fenêtre sur la machine de mesure** ; l'exemple lancé sans fenêtre en CI ; le poids de chaque module mesuré par la taille du binaire (DEC-101) |
| `presentation-L2` rythme | `PacingClock`, départ tardif (les trois règles du §3.12 : le signal comme réveil, la marge tirée du retard mesuré et calibré, le départ au signal quand dormir ne gagne rien), prévision du travail, attente précise (`park`, futex à échéance, minuteur de Windows si B1 ; aucun fil d'aide), choix d'`auto` des images en vol, limiteur (pas entier, plafond variable), `may_follow_sim`, modes par plateforme et leur changement, sources de rythme par plateforme (lien d'affichage : sa pose à la création de la surface et son `DisplayLinkSink` (`PresentHandle::link_sink`), l'application de ses réglages sur le fil principal, inscrites dans `handoff.rs` par une ligne de `src/module.rs`, la lecture du puits par `link_update` et l'entrelacement « regarder puis dormir » sur le port privé `LinkUpdates`, la décision et l'envoi de ses réglages, leurs refus et leur réessai, l'heure visée jamais passée tant qu'un lien sert et la réaction au refus `gpu.surface.target_time_with_link` ; objet d'attente, attente et heures de présentation, horloge du compositeur, chorégraphe), la publication de l'heure du prochain départ (lue par le fil des entrées brutes, §3.9), l'appel du sommeil de l'outil du fabricant sur ce fil, la règle du coût d'une bascule d'`auto` et son compte | `crates/t3dd_present/src/{pacing,late_start,predict,wait,cap,modes,rest}.rs`, `src/source/{display_link,waitable,present_wait,compositor,choreographer}.rs`, `src/settings/pacing.rs` | `presentation-L1` ; `frame-sortie-au-repos` (amendement 11) ; de `gpu.md` : les lots qui portent son amendement 1, lignes 11 à 14 (`metal-L1`, `d3d12-L1`, `d3d12-L4`, `vulkan-L4`), et, **dépendance ferme**, le contrôle du lien de `gpu.md` amendement 3, ligne 1 : la seconde partie de `metal-pont-L1` (`surface.rs` : le contrôle, la table du fil principal, le délégué), le type public du lien et de son contrôle à `gpu-L4`, branché par `metal-L1` ; **dépendance ferme** aussi, l'amendement 4 de `gpu.md` : ligne 1 (le réveil par `DisplayLinkSink`, `link_update`, `LinkUpdate` : le délégué et `link_update` dans la seconde partie de `metal-pont-L1`, les types publics à `gpu-L4`, branchés par `metal-L1`) et ligne 2 (le refus `gpu.surface.target_time_with_link`, dans les mêmes lots) ; `win32-pont-L1`, `android-pont-L1` pour leurs sources ; `gpu-L8` (la réouverture après une perte), pour le seul essai `device_loss_keeps_windows_and_recreates_surfaces` | `idle_present_thread_sleeps`, `in_flight_auto_switches_with_hysteresis`, `fixed_display_cap_uses_integer_divisor`, `vrr_cap_below_range_top`, `missed_image_never_doubles_present`, `present_mode_change_without_restart`, `present_mode_change_is_announced`, `late_start_goes_at_signal_when_wait_is_imprecise`, `late_start_margin_comes_from_measured_wait`, `system_image_requests_coalesce_into_one_image`, `present_passes_no_target_time_while_a_link_serves`, `link_settings_go_through_the_control`, `present_thread_rereads_the_link_after_every_park`, `display_link_ends_and_comes_back_with_its_surface`, `device_loss_keeps_windows_and_recreates_surfaces` (il demande la réouverture de `gpu-L8`) ; **et le dessin à la demande, défaut de tout hôte (amendement 10 ; `frame.md` amendement 21 point 28 et amendement 22 points 2 à 5)** : `image_due` à chaque rafraîchissement permis tant que le signal tourne, les demandes de la présentation (cadence, espace de couleur, réserve HDR, réglage de sortie), `present.status` par étage ; **et le repos de l'étage (amendement 11)** : `PresentStage::rest` et `system_image_requested_at`, le mot d'état de la sortie (`OutputStateWord`, dans `crates/t3dd_present/src/rest.rs`, neuf), les trois états du signal (`running`, `dated`, `paused`) sur chaque source, la pause du lien posée par le fil principal d'après l'état le plus récent (`src/source/display_link.rs`) ; le défaut `on_demand` au §9 de `frame.md` (la seule ligne) ; **ce lot attend `frame-sortie-au-repos`** (`frame.md` amendement 22 point 10 (d)), qui écrit la part du conducteur (`OutputActivity`, le critère du neuf, `rest`, `request_at`) : ce lot ne touche plus à `crates/t3dd_frame/src/conductor/**` ; essais `on_demand_output_draws_nothing_at_rest`, `background_rate_applies_per_output`, `moving_game_draws_every_refresh`, `paused_free_camera_keeps_drawing`, `output_activity_wakes_a_sleeping_window`, `background_delivery_requests_one_image`, `video_frames_shown_at_their_display_time`, `display_change_requests_one_image`, `input_wakes_output_once`, `first_image_after_rest_within_one_period`, `continuous_draws_at_rest`, `rest_pauses_the_signal_and_news_resumes_it`, `rest_race_loses_no_news`, `offscreen_dated_request_served_by_its_timer` (amendement 12, point 23 : un étage hors écran au repos, une demande datée : servie par son minuteur en `dated`, à son heure, sans réveil du conducteur avant) ; la suite de P1 rejouée sous le nouveau défaut (`frame.md` amendement 22 point 5) |
| `presentation-L3` marqueurs et latence | `ImageMarkers` et leur anneau (chaque champ marqué de son image), jalons du jeu et leur anneau, latence par image, erreur d'animation, compteurs des sources de saccade, indicateur de mesure (coin, niveau, taille), export CSV et colonnes de PresentMon ; commandes `present.latency.*`, `present.milestone.add` | `crates/t3dd_present/src/{markers,milestones,latency,animation_error,flash,export}.rs`, `src/settings/markers.rs`, `src/commands/{latency,milestone}.rs` | `presentation-L2` ; `gpu-L7` (temps GPU) | `late_marker_never_lands_in_a_reused_slot`, `milestone_is_read_with_its_image`, `markers_always_written` |
| `presentation-L4` caméra, reprojection, HDR | verrou avant la soumission (nœud), chemin `gpu` écrit et bloqué jusqu'à la lecture de ses règles, reprojection de rotation (éteinte), profils HDR (lecture, choix, reconfiguration, blanc de papier), contrat de la passe finale | `crates/t3dd_present/src/{latch,reprojection,hdr}.rs`, `src/settings/output.rs` | `presentation-L2` ; `frame-presentation-tardive` (le verrou avant la soumission rappelle `LatePresentation` avec `InputSinceBoundary`, §3.11) ; les premiers lots de `render-graph.md` et de `shaders-et-pipelines.md` pour la passe composée ; de `gpu.md`, les lots qui portent `rewrite_before_submit` (F12, P166) : `metal-pont-L2` (amendement 2, ligne 8) et les seconds jeux des frontières Vulkan et Direct3D 12 (`vulkan-pont-L2`, `d3d12-pont-L2`, amendement 1, ligne 16) | `camera_relatched_before_submit`, `hdr_profile_change_compiles_nothing` |
| `entrees-L2` carte et échantillonnage | la carte d'entrées du §3.10 (format, chargement en fond, lignes, éléments par position, profils de source, situations, gestes et leur table d'attente, refus au chargement, carte effective d'un joueur et son échange par époques), `InputSampler` (point d'accroche du nœud 1 ; il publie l'instant de sa dernière frontière et la période du pas, pour les lectures visées de XInput), `InputGlance`, le lien d'un joueur à son profil (la règle du joueur seul, le refus `input.player_has_no_profile`) ; commandes `input.map.get`, `input.map.validate`, `input.map.reload`, `input.situation.set`, `input.command.list`, `input.row.set`, `input.row.remove`, `input.row.clear`, `input.shape.set`, `input.element.wait`, `input.age.get` ; dans les commandes d'`entrees-L1`, l'argument `player?` d'`input.state.get`, le joueur et la source liés d'`input.device.list`, l'échantillonneur et la carte d'`input.status` (point 64) ; **et, par l'amendement 12 point 27, ce qui sert à toutes les plateformes et n'attend pas la question 10** : le plancher de réveil des axes (`axis_moved`, point 26), que tout producteur de manettes appelle, et la règle « la frontière et l'image lisent la valeur d'un axe absolu dans la case de l'appareil, jamais dans le dernier enregistrement » ; le choix du chemin des manettes (`pad_path` : `choose_pad_path`, pur, toutes cibles ; `auto` qui vaut `off` sans fenêtre ; `xinput` lu comme `auto` hors de Windows ; sous Windows, d'ici `entrees-gameinput`, GameInput vu absent et le repli pris, dit) ; les réglages `input.gamepad.path`, `input.gamepad.fallback`, `input.gamepad.axis_change_floor_permille` | `crates/t3dd_input/src/{map/{mod,format,rows,shape,gesture,situation,player,epoch},sampler,glance,axis_floor}.rs`, `src/native/{mod,pad_path}.rs`, `src/settings/{map,pad_path}.rs`, `src/commands/{map,row,situation,age}.rs` | `entrees-L1` ; `frame-accroche-entrees` (le point d'accroche du nœud 1, `InputSinceBoundary`, `LateInputValue`, `PacingMarker::InputSample` : demandes 1 et 2 du §13.6, codées dans `t3dd_frame`) ; l'amendement de `commandes.md` (puits typé) | `input_age_same_for_every_kind`, `injected_input_takes_the_real_path`, `injected_motion_seen_by_image_glance`, `input_replay_is_exact`, `two_local_players_two_sources`, `sub_step_press_is_never_lost`, `input_map_round_trips`, `input_map_load_off_frame`, `input_map_reload_keeps_held_keys`, `input_map_swap_waits_for_image_glance`, `ambiguous_rows_refused_at_load`, `held_gesture_timed_on_event_clock`, `player_row_written_through_settings`, `single_player_uses_the_only_profile`, `players_without_profile_are_refused_by_name`, `idle_step_costs_one_compare_per_ring`, `mouse_smoothing_off_by_default`, `image_glance_allocates_nothing` ; par le point 27 : `resting_pad_noise_under_floor_writes_nothing` (une source de manette d'essai qui rapporte un bruit sous le plancher : aucun enregistrement, la case avance, rien de neuf pour le conducteur), `slow_drift_crosses_the_floor`, `trigger_released_step_by_step_reads_zero` (une gâchette relâchée pas à pas, sur un octet : la valeur lue finit à 0, et le dernier pas est un événement), `axis_value_read_is_exact_under_the_floor` (la frontière et l'image lisent la valeur exacte d'un changement sous le plancher), `pad_path_falls_back_when_gameinput_is_missing`, `pad_path_blocks_when_fallback_is_refused`, `pad_path_forced_by_setting`, `windowless_auto_loads_no_pad_path`, `xinput_path_off_windows_reads_as_auto` |
| `exemple-L2` caméra lue au début de l'image | la commande `look` et sa ligne dans la carte de l'exemple (le profil de source de la souris y porte la sensibilité) ; la mire en bande panoramique, copiée décalée du lacet (largeur lue sur l'image, pixels par radian par règle, §12) ; la présentation tardive de la caméra au début de l'image | `examples/p2-fenetre/{src/look.rs,src/panorama.rs,input/map.ron}` | `exemple-L1`, `entrees-L2`, `presentation-L2`, `frame-presentation-tardive` (la présentation tardive de la caméra, `LatePresentation`) | la mire tourne à la souris et à l'injection, sur la machine de mesure ; l'image est une fonction pure du lacet (essai d'image par empreinte, sur le backend de référence) |
| `exemple-L3` rendu bindless minimal et caméra relue avant la soumission | une passe qui lit le bloc de la caméra par son adresse dans l'anneau d'envoi ; la caméra relue juste avant la soumission : l'exemple du brief de P2 | `examples/p2-fenetre/{src/scene.rs,shaders/**}` | `exemple-L2`, `presentation-L4`, `gpu-L7`, `metal-pont-L2` (`rewrite_before_submit` sous Metal), les premiers lots de `render-graph.md` et de `shaders-et-pipelines.md` | l'exemple du brief, sur la machine de mesure ; **critère de la porte de P2** : la porte l'attend (amendement 9 point 2) |
| `entrees-L3` manettes par gilrs | le fil `t3dd-input-pad`, la source de gilrs, la conversion de son heure, le lancement à la demande (Linux ; Windows, en repli seulement, quand une manette que XInput ne voit pas arrive ; macOS si forcé), la lecture de ce qui arrête les fils de gilrs et leur compte ; le plancher de réveil des axes appliqué à ses enregistrements d'axe (`axis_moved` d'`entrees-L2`, amendement 12 point 27) ; dans `input.status`, le chemin pris des manettes (gilrs) (point 64) | `crates/t3dd_input/src/pads/{mod,gilrs}.rs`, `src/settings/pads.rs` | `entrees-L1` ; `entrees-L2` (`axis_moved`, point 27) ; `libudev` admise comme bibliothèque du système sous Linux (question 5 (a), DEC-251), dite au rapport de P2 | `pad_thread_only_where_gilrs_serves`, `gilrs_threads_counted_after_stop` ; essais d'une source de manettes d'essai |
| `entrees-gameinput` les manettes sous Windows par GameInput (amendement 12, DEC-268 ; **P2**) | **dans la frontière** (`t3dd_win32_bridge`, Rust non sûr, sous `#[cfg(windows)]`) : FW7 (le chargeur refait selon la règle de Microsoft, GI4 : trois dossiers, chemin complet, plus haute version de fichier, l'interface v4 ; **les candidats essayés dans l'ordre, le suivant après un échec, un candidat échoué gardé chargé et jamais rappelé ; le premier moteur qui a servi gardé pour le processus, sa bibliothèque jamais déchargée** ; l'état des rappels épinglé et le répartiteur pris avant les rappels ; le répartiteur, sa poignée, les deux rappels, la table fixe des manettes), FW8 (**une tranche de `Dispatch` par passage, `Rearm::Again` tant qu'il reste du travail, le compte des passages vides (retour immédiat ou `Again`, point 25) et la poignée déclarée bloquée pour la session**, le parcours de l'historique, la paire d'horloges, la source `PadLoopSource` pour la boucle de FW2), les déclarations des interfaces v4 recopiées de l'en-tête de la version épinglée (avec sa mention MIT), la lecture des règles de PW29, PW30, PW32, PW40 à PW42, PW44, PW46, PW49 avant d'écrire chaque appel ; FW9 n'est pas écrite (P7). **Dans `t3dd_input`, en Rust sûr** : `GameInputPads` (les lectures en enregistrements : fronts par différence d'états, axes ramenés dans −1 à 1 et 0 à 1, chaque valeur dans la case et l'événement selon le plancher de réveil (`axis_moved` d'`entrees-L2`, point 27), éléments par position, heure ramenée à notre horloge, refus d'une heure trop loin, la resynchronisation après une lecture perdue de l'historique, les relâchés au départ et à la bascule), une **source GameInput d'essai** (des lectures datées, des arrivées et départs, une perte d'historique, un moteur absent, trop ancien ou d'une autre architecture, **une tranche qui laisse du travail, une poignée qui reste levée file vide, un `Dispatch` qui dit « il reste du travail » sans rien livrer, une manette posée qui rapporte un bruit**), la disponibilité de GameInput remise au choix du chemin d'`entrees-L2` (`GameInputAvailability`), l'événement `input.gamepad.path_changed`, l'événement `input.pad_history_lost`, les quatre réglages `input.gameinput.*` (les deux réglages `input.gamepad.*` neufs sont à `entrees-L2`, point 27), la ligne qui branche la session à la boucle de FW2 dans `native/windows.rs` d'`entrees-L4` (règle de partage), la commande `input.gamepad.status` (la valeur `GameInput` d'`InputPath` est écrite par `entrees-L1`, dont le fichier la porte : amendement 12 point 9), la page du manuel sur le chemin des manettes et le repli (DEC-273, point 22 : elle dit aussi que l'export Windows de P8 livrera les deux fichiers de Microsoft par défaut, sous la licence de Microsoft et ce qu'elle demande à la licence du jeu, que ces fichiers peuvent envoyer des données d'usage à Microsoft, comment les retirer, et, d'ici P8, comment un développeur pose GameInput lui-même : le redistribuable installé, ou les deux fichiers copiés à côté de l'exécutable) ; **ses lignes de manifeste** (règle de partage ci-dessus) | `crates/t3dd_win32_bridge/src/gameinput/{mod,loader,iface,session,drain,tests}.rs`, `crates/t3dd_win32_bridge/THIRD-PARTY-GameInput.md` (la mention MIT de l'en-tête, si elle y est) ; `crates/t3dd_input/src/native/{gameinput,gameinput_test_source}.rs`, `src/settings/gameinput.rs`, `src/commands/gamepad.rs` ; `docs/manual/gamepads.md` (sa ligne de sommaire par l'agent qui conduit) ; par la règle de partage : les deux options de `windows` dans `crates/t3dd_win32_bridge/Cargo.toml`, ses lignes `mod` dans `crates/t3dd_input/src/native/mod.rs` (à `entrees-L2`), la ligne du branchement dans `crates/t3dd_input/src/native/windows.rs` (à `entrees-L4`), la ligne `mod gameinput;` de `crates/t3dd_win32_bridge/src/lib.rs` | la porte de P1 ; `win32-pont-L1` (FW2 et `LoopSource`) ; `entrees-L2` (la table des éléments par position, le choix du chemin, `axis_moved`) ; `entrees-L4` (pour la seule ligne du branchement et la dépendance de `t3dd_input` à la frontière ; point 27) ; **la réponse du mainteneur à la question 10 du §13.4, posée au départ du lot avec les tailles, avant tout code** (DEC-268 ; la question 9 est tranchée, DEC-273) ; l'inscription de la crate élargie par l'agent qui conduit (DEC-086) ; **ne part pas avant que ce qui est commencé soit fini** (DEC-266) | `gameinput_brief_press_gives_two_fronts` (l'essai « appui d'une demi-image vu » : un appui et son relâché à une demi-image d'écart, dans un seul réveil, donnent deux fronts à leurs heures), `gameinput_age_is_that_of_a_key`, `gameinput_reading_keeps_its_system_time`, `gameinput_history_lost_is_counted_and_resynced`, `gameinput_departure_releases_held_buttons`, `gameinput_buttons_map_by_position`, **`gameinput_rest_wakes_nothing`** (la source d'essai sans lecture pendant dix secondes simulées ; **hors de Windows, où la boucle de FW2 n'existe pas**, l'essai vérifie ce qui est commun à toutes les cibles : la visée `due` de GameInput rend `None` au repos, aucune tranche n'est demandée, aucun `Again`, rien n'est écrit dans l'anneau ni dans les cases ; sous Windows, avec la source d'essai branchée à la vraie boucle, la boucle n'est jamais réveillée et aucun délai n'est armé), **`gameinput_path_allocates_nothing`** (allocateur qui compte, en régime, sur des milliers de lectures), **`gameinput_missing_runtime_falls_back`** (l'essai du repli de bout en bout, la session d'essai remettant sa disponibilité au choix d'`entrees-L2` : moteur absent, trop ancien, d'une autre architecture : le repli pris, la raison dite, l'événement émis, relâchés à la bascule ; joué ici avec la vraie disponibilité de la source d'essai, le choix lui-même étant à `entrees-L2`), `gamepad_status_tells_the_path_and_its_reason`, `gameinput_work_left_is_resumed_without_wait`, `gameinput_stuck_handle_falls_back_to_aims` — sur le Mac et toutes les CI ; et sur la CI de Windows : les essais de la frontière du §12 (dont `gameinput_runtime_rest_wakes_nothing`, `gameinput_handle_rearms_after_dispatch`, `gameinput_runtime_threads_counted` et `gameinput_leaves_raw_input_registration_alone`, avec le vrai moteur s'il y est, sinon sautés et dits ; la croissance de la mémoire privée du processus d'essai, relevée hors du processus) ; **avant la fusion** : `cargo check` et `cargo clippy` de **`t3dd_win32_bridge`** pour `x86_64-pc-windows-msvc` et `aarch64-pc-windows-msvc` sans avertissement **sur le Mac, si la question 10 est tranchée (a)** ; le code de Windows de `t3dd_input`, qui tire le C de l'allocateur, n'y est pas compilé (point 29) ; **pour lui, et pour tout si la question 10 est tranchée (b) ou (c), la règle de fusion du §13.1** (ligne « DEC-142 (3) pour le code de Windows ») : il fusionne sans compilation pour Windows, et la CI de Windows le compile et l'essaie à la porte de P2 ; `tools/check.sh`. **Laissé à une machine Windows** : B6, C-5, C-2 et C-7 avec de vraies manettes, par modèle (§12) |
| `entrees-L4` chemins natifs | entrées brutes de Windows (fil `t3dd-input-raw`, par la frontière, lancé dès que `window` est présent, ou sans fenêtre quand le chemin des manettes est nommé ; la session GameInput, que choisit `pad_path` d'`entrees-L2`, y est branchée par une ligne qu'écrit `entrees-gameinput`, qui vient après ce lot (point 27), avec la visée `due` qui sert GameInput sous un seuil de réveil posé ou une poignée déclarée bloquée), XInput par `rusty-xinput` **pour le repli** (`PadPoller`, seul lecteur, lectures visées par `ReadAims` avant chaque frontière et chaque départ, l'avance mesurée, la lecture au repos, **le plancher de réveil des axes par `axis_moved` d'`entrees-L2`** ; `ReadAims` sert aussi GameInput dans les deux cas dits), GameController avec le même plancher, le choix, dans le repli, entre XInput et gilrs par le retard lu, **la règle « un genre, un seul producteur »** (le mot des genres servis en natif, les bascules avec relâchés synthétiques), la lecture du source de `rusty-xinput`, GameController d'Apple (par la frontière) ; choix des chemins ; dans `input.status`, les chemins pris de la souris et des manettes (entrées brutes, XInput, GameController) (point 64) | `crates/t3dd_input/src/native/{windows,xinput,aims,apple,one_producer}.rs`, `src/settings/native.rs` ; par la règle de partage, ses lignes `mod` dans `src/native/mod.rs` (à `entrees-L2`) et la table des dépendances de Windows de `crates/t3dd_input/Cargo.toml` avec `t3dd_win32_bridge` et `rusty-xinput` (amendement 12, points 20 et 27) | `entrees-L2` (le choix du chemin, `axis_moved`, `src/native/mod.rs`), `entrees-L3`, `win32-pont-L1`, `apple-pont-L1` ; **et non plus `entrees-gameinput`**, qui l'attend (point 27 : le chemin des manettes de la machine de mesure, GameController, n'attend plus la question 10 ; sous Windows, d'ici `entrees-gameinput`, le repli sert, dit) | `one_press_one_front_per_platform`, `pad_kind_has_one_producer_on_windows`, `xinput_unseen_change_is_counted`, `xinput_read_aimed_before_each_use` ; CI de Windows ; machine de mesure (Apple) |
| `fenetre-L2` plateformes | lectures sûres de macOS (`NSScreen`), avis des écrans (Windows par la frontière, macOS par FA4), poignée de main d'Android, occultation et sortie d'iOS, faits `platform.a11y.*` (Windows, macOS, iOS), zones sûres (iOS, Mac à encoche, Android), lecture du chemin des manettes d'Android, et le plancher de réveil des axes appliqué à leurs enregistrements (`axis_moved`, amendement 12 point 27 ; essai `resting_pad_noise_under_floor_writes_nothing` rejoué sur ce producteur) | `crates/t3dd_platform/src/platform/{mod,macos,ios,android,windows,linux}.rs`, `src/accessibility.rs`, `src/safe_area.rs`, `src/settings/platform.rs` | `fenetre-L1`, `presentation-L1` ; `win32-pont-L1`, `apple-pont-L1` ; `entrees-L2` (`axis_moved`, point 27) | `surface_released_before_suspend_returns`, `display_change_notice_rereads`, `idle_window_never_polls` ; faits lus sur la machine de mesure |
| `basse-latence-L1` outils des fabricants | module `vendor_latency`, **pris par défaut pour l'hôte « jeu »** (question 2 (a), DEC-251) : `LatencyAssist`, chemins `engine`, `reflex`, `anti_lag`, `xell` (bloqué, pas en P2 : question 4 (a), DEC-251), sommeil appelé par le fil de présentation ; commande `vendor_latency.status` | `crates/t3dd_vendor_latency/**` | `presentation-L3` ; `frame-accroche-entrees` (le marqueur `PacingMarker::InputSample`, que les outils des fabricants demandent) ; F31 étendue de `gpu.md` (amendement 1, ligne 15) dans ses lots ; la ligne de la table des modules de `core.md` (§13.6) | `vendor_sleep_called_on_present_thread`, `markers_posed_with_module_off` ; conçu sans être mesuré |
| `win32-pont-L1` frontière de Windows | FW1 (seulement si B1 sous Windows le demande), FW2 (avec sa source de plus, `LoopSource`, scellée, et une source d'essai : amendement 12 ; `signaled(immediate)` rend `Rearm` (`Wait`, `Again`, `StopWaitingHandle`), l'attente à délai nul sur la seule poignée juste après un `Wait`, `StopWaitingHandle` qui fait ne plus attendre la poignée jusqu'à la fin de la session : point 11, chacun joué par la source d'essai), FW4, FW5, FW6 ; la lecture des règles de PW1 à PW4, PW6, PW8 à PW12, PW17, PW18, PW21 à PW28 avant d'écrire chaque appel | `crates/t3dd_win32_bridge/**` (`Cargo.toml` à sa table de lints propre), **sauf `src/gameinput/**`**, à `entrees-gameinput` (sa ligne `mod` dans `src/lib.rs` et ses deux options de `windows` dans `Cargo.toml`, par la règle de partage ; amendement 12, point 20) | la porte de P1 (question 7 (a), DEC-251) ; inscription par l'agent qui conduit (DEC-086) | essais des entrelacements et des classes du §10 sous la CI de Windows ; chaque bloc `unsafe` a son `// SAFETY:` |
| `apple-pont-L1` frontière d'Apple | FA1 à FA4 ; la lecture des règles de PA2, PA7, PA9 à PA11 ; PA12 (amendement 2) : chaque message sous la condition des systèmes qui l'ont, et leur liste au rapport, lue dans les en-têtes des SDK de la machine | `crates/t3dd_apple_bridge/**` | idem | essais du §10 sur la machine de mesure (sanitiseurs) |
| `android-pont-L1` frontière d'Android | FN1 à FN3 ; la lecture de la règle de PN8 | `crates/t3dd_android_bridge/**` | idem | essais du §10 (compilation croisée en CI ; appareil : conçu sans être mesuré) |
| `openxr-pont-L1` frontière OpenXR | FX1, FX2, FX4 : le chargeur, l'instance (et son extension de liaison : `XR_KHR_vulkan_enable` préférée, sinon `XR_KHR_vulkan_enable2` ; `XR_KHR_D3D12_enable`) et l'attente d'image, rien d'autre (question 8 (a), DEC-251 : la session, son début et sa fin d'image et la chaîne d'images sont à `gpu.md`, F33 ; amendement 2) ; la lecture des règles de PX1 et PX4 (PX6 et PX7 sont tenues, amendement 2) | `crates/t3dd_openxr_bridge/**` | idem (la porte de P1 ; inscription par l'agent qui conduit, DEC-086) ; la liaison d'OpenXR est écrite par l'amendement 7 de `gpu.md` | essais des entrelacements et des classes du §10 ; essais sur le runtime de simulation là où il tourne, sinon sautés et dits |
| `xr-L1` module `xr` (OpenXR) | session par `create_xr_session` de la réalisation ouverte, sur `t3dd-xr-frame`, fil de présentation de la sortie du casque (l'attente, le flot `XrFrameGate`, la surface du runtime : acquérir, présenter), vues, boucle pilotée par le runtime, source d'horloge `XrRuntime`, pose relue avant la soumission, la reprise bornée après `gpu.queue_busy` et ses comptes, le refus de la carte rendu tel quel, la réouverture d'une fois du module `gpu` sous les contraintes du runtime, filtre du regard et des mains, mode de mélange ; commandes `xr.*` ; réglages `xr.*`, dont `xr.busy_retry_margin_permille` (amendement 2) | `crates/t3dd_xr/**`, sauf `src/compositor/**` (à `xr-L2`) | `openxr-pont-L1`, `presentation-L2` ; de `gpu.md` : `vulkan-pont-xr` et `d3d12-pont-xr` (amendement 7 ; leurs essais avec une instance prennent `openxr` avec `loaded` en dépendance d'essai, `xr-L1` ne les porte pas), `gpu-L4` (`RuntimeConstraints`, `realization`) | `gaze_and_hands_never_logged`, `xr_busy_retry_is_bounded_by_the_runtime_deadline`, `xr_card_refusal_is_returned_unchanged` ; conçu sans être mesuré sur casque ; sur le runtime de simulation là où il tourne, sinon sauté et dit |
| `xr-L2` le casque d'Apple (amendement 2) | sous visionOS (et macOS 26) : la couche reçue demandée à `t3dd_gpu_metal`, ou le refus `xr.blocked { reason: "compositor_layer_not_received" }` ; `compositor_adapter`, l'ouverture sous l'adaptateur imposé, `create_compositor_session` sur `t3dd-xr-frame` ; la boucle par `CompositorFrameGate` (image suivante, heures prévues, attente de l'heure optimale de lecture, pose et vues en nombres, mise à jour, soumission, acquisition, présentation) ; l'état de la couche ; l'heure de présentation prédite en source `XrRuntime` ; la lecture de la base de temps des heures de la couche ; **seulement si une voie de réception de la couche est établie** (§3.17, §13.1) | `crates/t3dd_xr/src/compositor/**`, et sa ligne `mod` dans `src/lib.rs` de `xr-L1` (règle de partage) | `xr-L1` ; de `gpu.md` : `metal-pont-xr`, `metal-L1`, `gpu-L4`, et l'amendement qui porte les demandes 2 et 3 de ce design (§13.6 : la couche reçue, la pose de l'appareil) ; la voie de réception de la couche, décidée ; l'installation de la bibliothèque standard de Rust pour visionOS (accord du mainteneur, `gpu.md` §13.1) | `xr_compositor_blocked_until_a_layer_is_received` ; `cargo check` et `cargo clippy` pour `aarch64-apple-visionos` sans avertissement ; sur un casque ou son simulateur là où il tourne, la boucle d'une image, sinon sautée et dite ; conçu sans être mesuré |
| `bancs-L1` C-6, C-7, C-5 | `bench/latence` (protocole du §12, cas « début de l'image »), `bench/pacing` (C-6, avec B4 ; et, sous Metal, le cas « garde des images présentées contre sans garde » que `gpu.md` demande, amendement 5, ligne 13, §12), la partie présentation de `bench/scene-immobile-gpu` (réveils au repos un à un) ; leurs fiches | `bench/latence/**` (sauf `src/case_submit.rs`), `bench/pacing/**`, `bench/scene-immobile-gpu/src/presentation.rs` | `exemple-L2`, `presentation-L3` | les bancs lancés sur la machine de mesure ; C-6, C-7 et la part de C-5 publiés au rapport, avec la machine, la commande et le commit |
| `bancs-L2` B1, B2, B5, B6, B10 | `bench/pilote-de-rythme`, `bench/modes-de-presentation`, `bench/precision-limiteur`, `bench/entree-haute-frequence`, `bench/carte-entrees` ; leurs fiches | `bench/{pilote-de-rythme,modes-de-presentation,precision-limiteur,entree-haute-frequence,carte-entrees}/**` | `presentation-L2`, `entrees-L2`, `entrees-L4` | lancés sur la machine de mesure ; leurs chiffres fixent TM-P2 et TM-P3 (§13.2) |
| `bancs-L3` B3, B7, et le cas « relue avant la soumission » de C-7 | `bench/reprojection-tardive`, `bench/hdr-sortie`, le cas de `bench/latence` ; leurs fiches | `bench/{reprojection-tardive,hdr-sortie}/**`, `bench/latence/src/case_submit.rs` | `presentation-L4`, `exemple-L3`, `bancs-L1` | lancés sur la machine de mesure ; TM-P4 tranché |
| `presentation-L5` manuel | la page d'utilisation, en anglais | `docs/manual/presentation.md` | `presentation-L3`, `entrees-L2` | relecture |

**Le premier résultat visible : une fenêtre qui montre une image.** Il faut, dans l'ordre, et rien
d'autre :

1. **la porte de P1** (DEC-242), et de P1 ce que la table ci-dessus nomme pour `entrees-L1`,
   `fenetre-L1`, `presentation-L1` (`t3dd_module`, `t3dd_command`, `t3dd_settings`,
   `t3dd_collections`, `t3dd_tasks`, `t3dd_frame`), fusionné ;
2. **la remise du fil principal** : l'amendement de `core.md` écrit par l'agent qui conduit
   (§13.6), puis **codé dans la façade** `t3dd_engine`, par `core-L7b` ou par le lot de P2 que
   l'agent qui conduit ajoute pour cela (`facade-fil-principal`, §13.6) ;
3. de `gpu.md` : `metal-pont-L1` (déjà lancé, DEC-242), `gpu-L1`, `gpu-L2`, `gpu-L3`, `gpu-L4`,
   `metal-L1` (son §14, « Le premier aperçu »), dont la possession partagée du cœur de l'appareil
   par ses surfaces (amendement 5, ligne 6, P194, portée par `metal-pont-L1` et `gpu-L4`) ;
4. de ce design : `entrees-L1`, puis `fenetre-L1`, puis `presentation-L1`, puis `exemple-L1` ;
5. **avant `gpu-L3`, deux amendements écrits par l'agent qui conduit puis codés** (DEC-245 (e),
   DEC-246 (g)) : la tâche d'amorçage par worker d'`ordonnanceur.md` (avec la réserve de
   libération de chaque fil) et la route de la demande d'image du système de `frame.md` (son
   amendement 13, point 91, écrit ; codé par le lot `frame-demande-image`) ; ce sont des étapes du
   chemin, codées par les lots que l'agent qui conduit nomme dans `P2-lots.md`.

Onze lots nommés (quatre de ce design, six de `gpu.md`, un de la façade), plus le code de ces deux
amendements ; **rien d'autre de ce design**. **Aucun shader requis** :
la mire entre dans la couche par le chemin `copy`. Les lots `vulkan-L1` et `d3d12-L1` de `gpu.md`
donnent la même fenêtre sous Linux et Windows, vérifiée en CI hors écran, avec `presentation-L1`
sans changement. Aucune crate-frontière de ce design n'est sur ce chemin.

**Comptes des lots** : 25, inchangé par la troisième conformité (cinq pour les entrées, `entrees-gameinput` par l'amendement 12, deux pour la fenêtre, cinq pour la
présentation, trois pour l'exemple, trois pour les bancs, un pour les outils des fabricants, deux pour
le module `xr`, `xr-L2` par l'amendement 2, quatre pour les crates-frontière). `entrees-gameinput`
n'est pas sur le chemin de la première fenêtre.

## 15. Amendements

**Amendement 1 (2026-11-29)** : les lignes 1 à 8 portent au corps du design les huit réponses du
mainteneur aux questions du §13.4 (**validées par DEC-251**, toutes par l'option (a), la
recommandée) ; la ligne 9 dit ce qu'elles demandent aux autres designs et à la règle 05 ; la
ligne 10 dit en entier ce qui bouge face au design validé. Le statut et le bloc « Validation » ne
changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | Question 1 (a) : winit gardé ; une touche datée à sa réception, l'heure du système là où un chemin natif la donne (Windows, Apple), chaque chiffre disant quelle heure il porte ; l'heure de winit prise dès qu'une version la publie ; nos propres couches de fenêtres écartées | §11, §13.1, §13.4 |
| 2 | Question 2 (a) : `vendor_latency` pris par défaut pour l'hôte « jeu » ; `vendor_latency.mode = auto` prend l'outil du fabricant quand le pilote l'offre (extensions de Vulkan) ou que sa bibliothèque, livrée avec le pilote, a sa licence lue (Direct3D 12), `engine` sinon ; la ligne de la table des modules de `core.md` est demandée | §3.3, §9, §13.4, §13.6, §14 (`basse-latence-L1`) |
| 3 | Question 3 (a) : le seuil de C-7, médiane au plus 1,5 T et p99 au plus 2,5 T, sur la machine de mesure, à la caméra, une image en vol, à la cadence de l'écran, la borne calculée du moteur étudié publiée à côté ; la ligne de C-7 de la règle 05 est demandée. Le renvoi du défaut de `follow_sim` à « la question 3 », faux, devient TM-P1 | §2, §12, §13.4, §13.6 |
| 4 | Question 4 (a) : XeLL et GameInput pas en P2 ; la question se rouvre quand une machine Windows de mesure existe et que leurs licences sont lues (**pour GameInput, remplacée par DEC-268 le 2026-11-30 : GameInput dès P2, amendement 12** ; XeLL reste hors de P2) | §3.15, §6, §8, §10, §11, §13.1, §13.4, §14 (`basse-latence-L1`) |
| 5 | Question 5 (a) : `libudev` admise comme une bibliothèque du système (DEC-061 vise les crates livrées), dite au rapport de P2 ; la lecture des manettes en Rust sûr sous Linux, option (b), non retenue | §6, §10, §13.1, §13.4, §14 (`entrees-L3`) |
| 6 | Question 6 (a) : l'écart sur la caméra relue par la carte est accepté pour la porte de P2 ; `presentation-L4` lit les règles et allume le chemin s'il gagne (B3) | §13.1, §13.4 |
| 7 | Question 7 (a) : DEC-242 n'est pas étendue ; les quatre crates-frontière de ce design attendent la porte de P1 | §13.4, §14 |
| 8 | Question 8 (a) : la liaison d'OpenXR se fait dans les crates-frontière de Vulkan et de Direct3D 12 de `gpu.md`. `t3dd_openxr_bridge` ne garde que le chargeur, l'instance et la boucle d'images (FX1, FX2, FX4) ; FX3 (la session) et FX5 (la chaîne d'images) sont retirées, numérotation gardée ; PX2, PX3 et PX5 sont retirées, numérotation gardée, et passent à l'audit de `gpu.md` ; PX6 dit l'ordre de destruction entre les deux crates ; l'essai `xr_session_refused_until_audited` passe à `gpu.md` ; `openxr-pont-L1` et `xr-L1` attendent l'amendement de `gpu.md` et ses lots | §3.17, §8, §10 (dépendances, recoupement, fonctions, audit, comptes), §12, §13.2, §13.4, §13.6, §14 |
| 9 | **Ce que les réponses demandent ailleurs**, textes proposés dans le compte rendu de l'architecte, à verser par l'agent qui conduit : à `gpu.md`, la liaison d'OpenXR (réponse 8) ; à `core.md`, la ligne `vendor_latency` dans la table des modules pris par défaut (réponse 2) ; à `docs/regles/05-criteres-chiffres.md`, le seuil de C-7 (réponse 3) ; `libudev` au rapport de P2 (réponse 5). Les demandes du §13.6 d'avant la validation restent telles quelles | §13.6 |
| 10 | **Ce qui bouge face au design validé**, en entier : (a) un module de plus pris par défaut dans un jeu, `vendor_latency` ; (b) C-7 a un seuil ; (c) 15 fonctions natives au lieu de 17, 49 préconditions au lieu de 52, aucune `non tenue` au lieu de 2, 30 `non vérifiées` au lieu de 31 (FX3, FX5, PX2, PX3, PX5 retirées, passées à `gpu.md`) ; (d) un essai sort des lots de ce design (`xr_session_refused_until_audited`, à `gpu.md`) ; (e) aucun réglage, aucune commande, aucune constante, aucun lot de plus ou de moins ; aucune question neuve ; aucun chiffre mesuré | toutes les sections citées |

**Amendement 2 (2026-11-29)** : accorder ce design à l'amendement 7 de `gpu.md` et à ses retouches
(commits `235df3ed`, `15d7e818`, `e458f819` ; DEC-251, DEC-252 ; DEC-253 ne touche pas ce design),
qui ont changé ce que les deux designs disent du casque et des systèmes d'Apple. Les lignes 1 à 10
portent les vingt et un points de la relecture de conformité de cet amendement de `gpu.md` (phrases
de ce design devenues fausses) et les cinq points de la réponse de son architecte ; la ligne 11 porte
ce qui a été trouvé en plus à la relecture des deux designs l'un contre l'autre ; la ligne 12 dit ce
qui est demandé ailleurs ; la ligne 13 dit en entier ce qui bouge face au design validé. Précisions
sans question (DEC-233). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **tvOS 18 et visionOS 2 au plancher** (DEC-252) : l'en-tête nomme l'amendement 7 de `gpu.md` et ses retouches ; A3 et Q-12 disent le lien d'affichage présent sur les cinq systèmes du plancher ; la colonne d'Apple de la table des chemins devient « macOS, iOS, iPadOS, tvOS et visionOS » (le chemin d'iOS, conçu sans être compilé ni mesuré), et « Autres » ne garde que le Web ; les refus « par leur nom d'ici la question 10 » sont retirés ; au §13.4, les questions 10, 11 et 12 de `gpu.md` sont dites tranchées | en-tête, §2, §3.2 (A3), §3.5, §13.4 |
| 2 | **Le module `xr` et ses dépendances** : `t3dd_xr` active l'option Cargo `xr` de la réalisation de la carte, selon la cible (`t3dd_gpu_vulkan`, `t3dd_gpu_d3d12`, `t3dd_gpu_metal`) ; il nomme les types d'`openxr` sans option, pour passer l'instance à `create_xr_session` ; non choisi, rien de tout cela n'est compilé | §3.3, §10 (dépendances) |
| 3 | **La session d'OpenXR telle que `gpu.md` l'écrit** : FX2 crée l'instance avec `XR_KHR_vulkan_enable` quand le runtime l'offre, sinon `XR_KHR_vulkan_enable2` (sous Direct3D 12, `XR_KHR_D3D12_enable`), et prête l'instance ; les contraintes du runtime passent en simples valeurs (`RuntimeConstraints`), et l'allumage du module peut rouvrir une fois le module `gpu` ; la session vient de `create_xr_session` de la réalisation, qui rend `XrSessionParts` (l'enveloppe `XrSession`, l'attente `openxr::FrameWaiter`, le flot `XrFrameGate`, la surface du runtime) ; FX4 ne garde que l'attente et les modes de mélange : **le début et la fin d'une image sont appelés par `t3dd_xr` sur `XrFrameGate`**, une crate-frontière n'employant aucune crate du moteur | §3.17, §10 (FX2, FX4, table de recoupement, crates-frontière) |
| 4 | **Le verrou, carte par carte** : `xr.session.create` rend tel quel le refus de la carte, `gpu.path_blocked { capability: "xr_session", reason }`, tant que la liste du verrou de la frontière de la carte ouverte n'est pas vide ; une carte ne s'ouvre jamais par la lecture d'une autre ; la ligne `[xr]` de la table des chemins le dit | §3.5, §3.17, §9 |
| 5 | **`t3dd-xr-frame`, fil de présentation de la sortie du casque** : il crée l'instance et la session (`create_xr_session`, ou `create_compositor_session` sous visionOS), qui n'en sortent jamais, avec l'attente, le flot ou la boucle de la couche, et la surface du runtime ; aucun `t3dd-present-<n>` pour un casque ; l'attente du runtime, sans délai dans son API, est non bornée, comptée et dite | §3.6, §3.17, §5, §6, §11 |
| 6 | **La reprise après `gpu.queue_busy`** (point 21 de la conformité ; m2) : `t3dd-xr-frame` cède son tour par `yield_now` et refait l'appel (`XrFrameGate::begin`, `end`, `acquire` et `present` d'une surface de runtime) jusqu'à l'échéance du runtime moins une marge ; réglage neuf **`xr.busy_retry_margin_permille`** (défaut 500 ‰ de la période d'affichage du runtime, sa provenance écrite, bornes 0 à 1 000, prise d'effet immédiate) ; la borne passée, l'image est perdue et comptée (`LostReason::RuntimeQueueBusy`) ; comptes `busy_retries`, `busy_lost` et la plus longue suite, dans `xr.status` ; TM-P5 ; coût : rien sur le chemin d'une soumission, rien pour un jeu sans casque | §3.17, §4, §9, §13.2 |
| 7 | **PX6, PX7** : l'ordre de destruction est tenu par la possession (la session tient son instance, `SessionInner` ; l'instance tient son chargeur, X2, source d'`openxr` 0.22.0 lue) : PX6 passe de `non vérifiée` à `possession` ; aucun objet d'OpenXR ne quitte `t3dd-xr-frame` : PX7 passe de `non vérifiée` à `type`, aucune marque n'est plus posée à la main (trois au lieu de quatre) ; PX4 dit l'ordre entre FX4 et `XrFrameGate` | §10 (invariant 2, classes, PX4, PX6, PX7, comptes) |
| 8 | **Le casque d'Apple** (points 16 et 17 de la conformité ; point 1 de la réponse) : la voie est écrite et bloquée : textures et boucle dans la frontière Metal de `gpu.md` (F34, `CompositorFrameGate`, lot `metal-pont-xr`), pas dans une crate-frontière de ce design ; la boucle sur `t3dd-xr-frame` ; l'heure de présentation prédite en source `XrRuntime`, l'échéance de rendu pour la borne de la reprise, les vues et la pose en nombres ; l'état de la couche ; **la réception de la couche par une application écrite en Rust n'est pas établie** (Apple ne documente qu'une scène SwiftUI, C1 à C3) : bloquée par son nom, `xr.blocked { reason: "compositor_layer_not_received" }`, écart au §13.1 ; la couche reçue va tout droit à la frontière Metal ; lot neuf **`xr-L2`** | §3.2 (C1 à C3), §3.5, §3.17, §8 (T-XR-2), §9, §13.1, §13.3, §14 |
| 9 | **Les essais** (point 5 de la réponse) : `xr_session_refused_until_audited` est à `gpu.md` et couvre les trois frontières, Metal compris ; ses essais avec une instance prennent `openxr` avec `loaded` en dépendance d'essai, `xr-L1` ne les porte pas ; essais neufs `xr_busy_retry_is_bounded_by_the_runtime_deadline`, `xr_card_refusal_is_returned_unchanged` (`xr-L1`), `xr_compositor_blocked_until_a_layer_is_received` (`xr-L2`) | §12, §14 |
| 10 | **Les lots** : `openxr-pont-L1` ne lit plus que PX1 et PX4, la liaison de `gpu.md` étant écrite ; `xr-L1` dépend de `vulkan-pont-xr`, `d3d12-pont-xr` et `gpu-L4`, et ne possède plus `src/compositor/**` ; `xr-L2` neuf ; T-XR-1, la liaison écrite et bloquée ; le risque de la liaison « pas encore écrite » est accordé ; au §13.6, la demande de la réponse 8 est dite servie | §8, §13.2, §13.6, §14 |
| 11 | **Trouvé en plus, à la relecture des deux designs** : (a) **winit 0.30.13 n'a aucun chemin sous tvOS ni visionOS** (ses scripts de construction, lus dans le cache de cargo : W8), alors que `gpu.md` y attache sa surface à une vue d'UIKit : winit n'y est pas pris, le module `window` y est bloqué par son nom (`module.blocked { capability: "window.system" }`), écart à DEC-142 (3) au §13.1, levé par une version stable de winit qui les porte ; prendre la préversion 0.31 ou écrire notre propre chemin est écarté (§11) ; (b) **la frontière d'Apple de ce design sous tvOS et visionOS** : chaque message sous la condition des systèmes qui l'ont, ligne neuve **PA12** (`non vérifiée`, relue au lot `apple-pont-L1`), comme P207 de `gpu.md` ; (c) FX4 n'appelle pas `XrFrameGate` (ligne 3), contre une phrase du §13.6 de `gpu.md` | §3.2 (W8), §3.3, §3.5, §10 (`winit`, `t3dd_apple_bridge`, PA12), §11, §13.1, §13.3, §14 (`apple-pont-L1`) |
| 12 | **Ce qui est demandé ailleurs**, textes proposés dans le compte rendu de l'architecte, à verser par l'agent qui conduit : à `gpu.md` §13.6, trois demandes (la précision sur FX4 ; la couche reçue tenue par la frontière Metal et un appel sûr de `t3dd_gpu_metal` qui la rend ; la pose de l'appareil d'ARKit posée sur l'image dans la frontière Metal, rendue en nombres) ; à `docs/plan/P2-lots.md`, les lignes `openxr-pont-L1`, `xr-L1`, `apple-pont-L1`, `fenetre-L1` et la ligne neuve `xr-L2` | §13.6 |
| 13 | **Ce qui bouge face au design validé**, en entier : (a) un réglage neuf, `xr.busy_retry_margin_permille` (95 réglages, 4 `xr.*`) ; une raison de perte neuve, `LostReason::RuntimeQueueBusy` ; aucun code de refus neuf (`gpu.path_blocked`, `xr.blocked`, `module.blocked` existent ; deux valeurs neuves de leurs champs : la capacité `window.system`, la raison `compositor_layer_not_received`) ; aucune commande neuve (38) ; (b) 15 fonctions natives (FX2 et FX4 redécrites) ; 50 préconditions au lieu de 49 (PA12) ; `non vérifiée` 29 au lieu de 30 (PX6, PX7 tenues ; PA12 neuve) ; 21 tenues au lieu de 19 ; trois marques à poser à la main au lieu de quatre ; comptes refaits par script ; (c) un lot neuf, `xr-L2` (24 lots) ; (d) trois essais neufs ; une ligne TM-P5 ; (e) deux écarts au §13.1 (la fenêtre sous tvOS et visionOS ; le chemin visionOS, écrit et bloqué, qui remplace « non tenu en P2 ») ; quatre alternatives rejetées de plus ; (f) sources neuves W8, X2, C1 à C3 ; (g) aucune question écrite au design ; aucun chiffre mesuré ; aucun `unsafe` neuf dans les crates de ce design | toutes les sections citées |

**Amendement 3 (2026-11-29, DEC-258, décision du mainteneur)** : la fenêtre d'abord. Au §14, « attend la porte de P1 » ne vaut plus pour les lots du chemin de la première fenêtre que ce design possède : `entrees-L1`, `fenetre-L1`, `presentation-L1` et `exemple-L1`. Chacun part dès que ce qu'il emploie est fusionné dans `develop`, ou depuis la branche du lot dont il dépend une fois ce lot passé par un tour de relecture complète (il ne fusionne alors qu'après lui). Les autres lots de ce design attendent toujours la porte de P1. Rien d'autre ne change : chaque lot garde sa relecture complète, sa conformité et ses contrôles ; l'ordre et l'état de chaque lot du chemin sont dans `docs/plan/P2-lots.md`.

**Amendement 4 (2026-11-29)** : accorder ce design à l'amendement 8 de `gpu.md` (ligne 1, et ses
retouches, ligne 17), que sa conformité a demandé. Sous Apple, **le puits du lien garde l'image la
plus récente** : le délégué de la frontière y met chaque mise à jour par `force_push` dans une
`ArrayQueue` d'une place partagée avec la surface ; si la place était prise, l'image d'avant, dont
l'échéance est passée, est lâchée sans présentation sur le fil principal et comptée par la
surface (`link_replaced`) ; `link_update` la prend par `pop`. Avant : un canal d'une place
(`try_send`, `try_recv`) gardait la plus ancienne et refusait la neuve. Ce que cela change ici :
§3.6 (le fil principal, le délégué, l'arrivée de l'image, et **pendant un prêt**, où chaque mise à
jour qui arrive remplace celle qui attendait au lieu d'être lâchée), §5 (la table des fils et celle
des réveils), §6 (ce que paie une image :
une comparaison-échange et, place prise, la libération de l'image remplacée sur le fil principal,
un `pop` sur le fil de présentation, ni allocation ni verrou, **le même coût** qu'avant), §11
(l'alternative d'un fil qui attendrait sur un canal à la place du puits, écartée comme avant), §12
(le port `LinkUpdates` de l'essai : une file d'une place où la plus récente gagne). Ce que le
joueur y gagne, sous macOS : une période d'écran de latence de moins chaque fois que le fil de
présentation prend une mise à jour de retard. Vulkan et Direct3D 12 n'ont pas de lien qui livre des
images : rien n'y change. Aucun réglage, aucun essai, aucun code de refus, aucune dépendance neufs
dans ce design ; aucun lot ne change. Le statut et le bloc « Validation » ne changent pas.

**Amendement 5 (2026-11-29, validé par DEC-233)** : le contrat des modules repris (`core.md` amendement 25 points 56 à 84). (m10) lignes `entrees-L1` à `entrees-L4`, `fenetre-L1`, `presentation-L1` du §14 : `t3dd_tasks` (`spawn_dedicated`) devient `ModuleOpener::spawn_dedicated` (`core.md` amendement 25 point 57), gardé par le module pour ouvrir un fil par sortie ou le fil de manette après sa préparation ; les faits `display.*` et `platform.a11y.*` sont déclarés par `fact` et publiés par `FactOutbox` (`core.md` amendement 25 point 59) (§14). Le statut et le bloc « Validation » ne changent pas.

**Amendement 6 (2026-11-29, validé par DEC-233)** : l'amorçage des fils qui appellent la frontière de la carte graphique (`ordonnanceur.md` amendement 31 point 13 ; `gpu.md` amendement 8 ligne 42). **Amorçage** : le corps de `t3dd-present-<n>` (appels F21 dans une réserve de libération, lecture de la table des objets) et, là où il appelle la frontière Metal (visionOS), celui de `t3dd-xr-frame`, appellent **en premier** la fonction d'amorçage du module de la carte graphique (`ordonnanceur.md` amendement 31 point 13 ; `gpu.md` amendement 8). Ni `gpu-L3` ni `metal-L1` n'en dépendent ; `presentation-L1`, si. (§5, la table des fils ; §14.) Le statut et le bloc « Validation » ne changent pas.

**Amendement 7 (2026-11-29, validé par DEC-233)** : ce que le contrat des modules donne au module des entrées (`core.md` amendement 25 points 131, 132 et 134). **Point 1** : (besoin d'`entrees-L1` ; `core.md` amendement 25 points 131 et 132) `input` déclare `offers("window_ring")`. Sa préparation ouvre l'anneau du producteur `Window` (`InputRings::open_producer`) et l'offre. `window` déclare `takes("input", "window_ring")` ; sa préparation prend le bail et le passe à sa boucle, qui convertit une fois en `ProducerRing`. L'anneau revient à `input` quand le bail tombe, et ne se refait jamais tant qu'`input` vit. Lots : `entrees-L1` (l'offre), `fenetre-L1` (la prise) (§14). **Point 2** : (besoin d'`entrees-L1` ; `core.md` amendement 25 point 134) `input` garde `ctx.clock()` de sa préparation. Au nœud S3, `serve` lit l'heure pour regrouper `input.ring_overflowed`, au plus une fois par `input.report_interval_ms` et par producteur. Lot : un troisième temps d'`entrees-L1`, après `modules-garde` (`core.md` amendement 25 point 195, `TopicEmitter`) : les sujets `input.ring_overflowed`, `input.device.added` et `input.device.removed` déclarés dans le jeu de commandes du module ; leurs émetteurs faits à la préparation ; la minuterie du module à `input.report_interval_ms` ; `serve` qui dit, au plus une fois par intervalle et par producteur, les débordements depuis le dernier dit ; `input.device.added` et `input.device.removed` émis par la frontière quand elle remet le branchement ou le retrait d'un appareil (amendement 8 point 46), une lecture atomique quand personne n'écoute ; un essai pour chacun. D'ici là, le compte `overflowed` de chaque producteur se lit par `input.status`, et `input.report_interval_ms` n'a pas de lecteur (§14). La minuterie ne tourne pas au repos : la frontière, quand elle voit un débordement, demande le service du module ; `serve` dit le débordement et arme la minuterie d'un intervalle ; un intervalle sans débordement la désarme. Un module qui ne déborde jamais ne paie aucun réveil (D16, C-5). **Point 3** : (mineur 9 ; **précise** le point 1) Tant que l'anneau de `Window` repose dans sa place (`window` éteint, `input` allumé), le producteur compte « ouvert » : l'anneau existe et garde ce qu'il tient, même si aucun écrivain n'y écrit. `input.status` le dit ainsi (« ouvert » veut dire « l'anneau existe »), et le manuel d'`entrees-L1` aussi (§14). Le statut et le bloc « Validation » ne changent pas.

**Amendement 8 (2026-11-29, validé par DEC-233)** : les arrêts de l'auteur du lot `entrees-L1` et de sa conformité courte (majeurs 1, 5 à 8 ; mineurs 3, 4, 5, 8 à 11 ; amendements A1 à A3 et précisions P4 à P10 de l'auteur). Les points 1 à 7, 9 et 15 servent d'abord le chemin de la fenêtre (DEC-258) : `fenetre-L1` les appelle. Un réglage retiré (`input.text_ring_bytes`), deux neufs (`input.inject.devices`, `input.background`) ; cinq codes de refus neufs ; aucun lot neuf, aucune dépendance neuve, aucune écriture atomique, aucune allocation ni aucun verrou de plus par événement (ce qui s'ajoute par événement, une comparaison ou le test d'une valeur locale, et pour gilrs et un kit une lecture relâchée, est dit point par point : points 2, 4 et point 26). Conformité : conforme après retouches (aucun bloquant, quatre majeurs, huit mineurs), **levés par les points 23 à 36, versés le 2026-11-29** ; les textes qu'ils corrigent sont accordés en place. Seconde relecture : conforme après retouches (un majeur, levé par le point 37 ; six mineurs). Le statut et le bloc « Validation » ne changent pas. **Points 38 à 43 versés le 2026-11-29** (les six mineurs de la seconde relecture ; textes accordés en place). **Points 44 à 53 versés le 2026-11-30** (la relecture du code des anneaux : un seul écrivain du focus, les fins de doigt, le retrait remis). **Points 54 à 60 versés le 2026-11-30** (la relecture de conformité des points 44 à 53 et la troisième zone de la relecture du code : la fin d'un doigt remise par la frontière, le jeu de conformité à la perte du focus, l'ordre du retrait, trois essais nommés). **Points 61 à 71 versés le 2026-11-30** (ce que la conformité courte du module des entrées demande : le compte de la frontière, l'appel trop long, la file pleine, ce qui vient d'autres lots, les événements du module à un troisième temps, `dry_run`, l'ordre de fusion avec la façade, les fichiers du lot, la borne des producteurs d'un kit, les deux causes de `input.text_too_long`, `dry_run` des commandes `window.*` et `xr.*`). **Point 72 versé le 2026-11-30** (la conformité des points 61 à 71). **Points 73 à 77 versés le 2026-11-30** (les précisions demandées par l'auteur du module des entrées : la surface publique de `t3dd_input`, le texte vide refusé, la borne d'un identifiant d'appareil ; deux écarts lus dans le code). **Point 78 versé le 2026-11-30** (la porte d'injection en deux temps ; `InputError::RingFull` retiré). **Points 79 à 90 versés le 2026-11-30** : ce que le second tour de relecture d'`entrees-L1` fait trancher (étude relue par celui qui conduit). **Point 91 versé le 2026-11-30** (ce que la conformité des points 79 à 90 accorde en place). **Points 92 à 97 versés le 2026-11-30** : ce que le troisième tour de relecture d'`entrees-L1` fait trancher (étude relue par celui qui conduit). **Point 98 versé le 2026-11-30** : ce que la conformité des points 92 à 97 accorde en place. **Points 99 à 101 versés le 2026-11-30** : ce que l'auteur d'`entrees-L1` a trouvé en codant les points 92 à 98 (l'essai d'`input.background` refait ; une demande à `ordonnanceur.md` au §13.6). **Point 102 versé le 2026-11-30** : ce que la conformité des points 99 à 101 accorde en place.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **La perte du focus, par l'anneau** (remplace, au §3.9 « La perte du focus », la phrase « le fil principal écrit un relâché synthétique pour chaque touche et bouton tenus par cette fenêtre » ; majeur 5). `ProducerRing::focus_lost(window, time) -> Released` écrit, pour chaque bouton (touche, bouton de souris) tenu par un appareil **de cet anneau**, un relâché marqué `SYNTHETIC` qui porte la fenêtre `window` qui perd le focus, et efface son bit tenu sur le tableau. Il ne fait rien quand `input.focus_loss.release` est faux : un mot atomique d'`InputShared`, posé par le module `input` au point de service ; le module `window` ne lit aucun réglage d'`input`. **Pourquoi « de cet anneau » et non « de cette fenêtre »** : le système ne donne le clavier qu'à une fenêtre à la fois, si bien que les boutons que tiennent les appareils de l'anneau sont ceux de la fenêtre qui le perd ; un vrai relâché qui arrive ensuite, dans une autre fenêtre, ne change rien, et la frontière le jette par le filtre des fronts. Garder une fenêtre par bouton tenu coûterait une écriture de plus à chaque front pour un cas que le système exclut. **Qui l'appelle** : le fil principal, à l'avis de perte du focus d'une fenêtre, avant tout autre enregistrement de cette fenêtre, sur chaque anneau qu'il écrit : celui du producteur `Window` (`fenetre-L1`) ; celui de GameController quand `entrees-L4` le pose. **Ce qu'il coûte** : rien sur le chemin d'un événement. À chaque perte du focus seulement : une lecture du mot du réglage ; un parcours des cases de l'anneau, tenues dans un mot de bits local à l'anneau (`input.devices.max` bits, réservé à l'ouverture, tenu par `attach` et `detach`) ; huit mots tenus par case (point 9) ; et, par bouton tenu, un « et » atomique et une écriture dans l'anneau. Aucune allocation, aucun verrou, aucune attente. Anneau plein : le relâché se compte comme un débordement, le bit est déjà effacé, et la resynchronisation de la frontière suivante écrit le front (§3.9, « Anneau plein »). La même remise à zéro, interne à la crate et sans la condition du réglage, sert la bascule d'un genre servi en natif (§3.9, `entrees-L4`). Essai `focus_loss_releases_every_held_button` (`entrees-L1`) ; `focus_loss_releases_held_keys` (`fenetre-L1`) le joue de bout en bout. | §3.9, §4, §6, §14 |
| 2 | **Les touches synthétiques de winit sont ignorées.** winit 0.30.13 écrit lui-même des appuis synthétiques pour les touches tenues quand une fenêtre prend le focus, et des relâchés quand elle le perd, sous X11 et Windows seulement (`KeyboardInput.is_synthetic`, W9). Le producteur `Window` ne les écrit pas. La perte du focus suit ainsi une seule règle sur toutes les plateformes (point 1), et une touche pressée pour une autre application (Alt tenu pendant un changement de fenêtre) n'arrive jamais au jeu comme un appui. Une touche tenue au retour du focus n'est pas vue tenue ; son vrai relâché ne change rien et la frontière le jette : le joueur n'a jamais à appuyer deux fois (CL-14). Coût : le test d'un booléen par événement de clavier, sur le fil principal. Essai `winit_synthetic_keys_are_ignored` (`fenetre-L1`). | §3.9, §12, §14 |
| 3 | **Un seul jeton d'arrêt : `DedicatedContext` de `t3dd_tasks`** (majeur 1, P5 ; mineur 7). La fonction d'un fil dédié le reçoit (`ordonnanceur.md` §4 ; `should_stop`, une lecture atomique ; `index` par `core.md` amendement 25 point 103). Il remplace `StopToken` au §4 : `InputProducer::run(&mut self, out: &mut ProducerRing, stop: &DedicatedContext)`. `t3dd_input` ne définit aucun jeton. La variante à drapeau (`of_flag`) part : le jeu de conformité fait tourner le producteur sur un fil dédié d'un ordonnanceur que l'essai démarre (`check_producer` reçoit `&Scheduler`, comme le code le fait déjà), et rien d'autre n'en a besoin. Le paramètre `board` part aussi : un producteur ne lit du tableau que le mot des genres servis en natif, par `ProducerRing::served_natively(kind) -> bool` (la lecture atomique que §3.9 compte déjà), et n'écrit le tableau que par son anneau (majeur 4). Au §4, « `StopToken` d'`ordonnanceur.md` » devient « `DedicatedContext` d'`ordonnanceur.md` » (le `StopToken` cité venait en fait de `frame.md`). `frame.md` garde pour l'instant son enveloppe `StopToken` : l'amendement 20 de `frame.md`, point 191, la retire, hors du chemin de la fenêtre. Coût : nul. | §3.20, §4 |
| 4 | **L'ordre de la fusion, et une heure qui ne recule jamais** (précise §3.10 « L'ordre » ; P9). (a) **Dans un anneau, l'heure ne recule jamais.** `ProducerRing` garde l'heure de son dernier enregistrement. Un enregistrement daté plus tôt prend cette heure-là, perd le drapeau `SYSTEM_TIME` et se compte (`time_raised`, par producteur, lu par `input.status`). C'est le cas d'une heure du système acceptée juste après une heure refusée et ramenée à la réception (§3.9). Coût : une comparaison et une écriture locale par enregistrement, sur le fil du producteur. (b) **Pour la file d'injection, à plusieurs écrivains, la règle se tient au lecteur** : la frontière relève l'heure de la tête qu'elle prend de la file à celle de la dernière injection prise, dès qu'elle la prend, avant de la comparer aux autres têtes. Coût : une comparaison par enregistrement injecté. (c) **La fusion** : la frontière fusionne les **têtes** des anneaux et de la file, par heure, puis producteur (l'ordre du point 12), puis numéro d'ordre. Dans un anneau, l'ordre est celui de l'anneau. Un enregistrement daté après l'instant de la frontière attend la suivante, et ceux qui le suivent dans son anneau aussi. Avec (a) et (b), chaque anneau est trié par heure, et la fusion des têtes est un vrai tri par heure : la durée d'un geste (`held`, `tap`) n'est jamais négative. Essai `producer_time_never_goes_back` (`entrees-L1`). | §3.9, §3.10, §9 (`input.status`) |
| 5 | **Le texte voyage dans la charge, en morceaux** (remplace l'anneau de texte, §3.9, §6, §9 ; A3, mineur 11). Un texte est coupé, aux limites de caractère, en morceaux d'au plus `TEXT_PIECE_BYTES` = 35 octets, une constante de format : les 36 octets de la charge moins l'octet de la longueur. Chaque morceau est un enregistrement `Text` (point 15), écrit à la suite dans l'anneau de son producteur. Un anneau n'a qu'un écrivain, donc les morceaux d'un texte se suivent, et le lecteur les met bout à bout. Tous les morceaux d'un texte sauf le dernier portent le drapeau `TEXT_CONTINUES` (le bit 5 de `RecordFlags`, libre) : un lecteur qui veut le texte entier (un champ qui valide une saisie) sait où il finit, même quand une frontière le coupe entre deux pas ; un lecteur qui prend le texte au fil n'en a pas besoin. Un producteur écrit un texte entier ou le compte entier (ci-dessous), donc le dernier morceau vient toujours. Coût : nul, un bit d'un octet déjà écrit. **Pourquoi** : un seul format pour l'entrée réelle et l'entrée injectée, puisque la file d'injection ne porte que des enregistrements (§3.10, PIL-13) ; plus d'anneau d'octets par producteur ni de copie octet par octet ; une frappe (1 à 4 octets) tient en un enregistrement. `ProducerRing::text` écrit le texte entier, ou le compte entier comme un débordement : une lecture de la place libre de l'anneau par texte, jamais par touche. Ce qui part : le réglage `input.text_ring_bytes` ; la ligne « anneau de texte » du §6 ; le booléen d'`InputRings::open_producer` ; la tranche d'octets du rappel de `InputRings::drain`, qui ne rend plus que `&InputRecord` (le texte se lit dans la charge, par `InputRecord::text() -> Option<&str>`, au plus 35 octets vérifiés). Au §3.9, « la chaîne que winit donne est recopiée dans l'anneau de texte, et l'enregistrement en porte la position et la longueur » devient « la chaîne que winit donne est coupée en morceaux, chacun dans la charge d'un enregistrement ». Coût : moins qu'avant, sur le producteur et à la frontière ; un texte de méthode de saisie de n octets prend n ÷ 35 enregistrements de l'anneau, arrondi au-dessus. | §3.9, §4, §6, §9 |
| 6 | **Les doigts : `input.touch.max_points` a son lecteur** (mineur 5). `ProducerRing::touch` reçoit l'identifiant de doigt du système (`finger: u64`, celui de winit, qu'un doigt neuf peut reprendre après la fin du précédent, W9). Il lui donne une place, de 0 à `input.touch.max_points` − 1, au début du toucher, et la rend quand il reçoit la fin ou l'annulation, que l'enregistrement tienne ou non dans l'anneau. `focus_lost` et `detach` écrivent un `Cancel` synthétique, marqué `SYNTHETIC`, pour chaque doigt encore posé (de tous les appareils de l'anneau pour `focus_lost`, de l'appareil qui part pour `detach`), et rendent sa place ; la resynchronisation après un débordement ne touche pas aux places. Coût : à la perte du focus et au retrait seulement, un parcours des `input.touch.max_points` places, locales à l'anneau. Une fin de doigt qui ne tient pas dans l'anneau est remise par la frontière qui suit, en `Cancel` synthétique (points 45 et point 54). Le code de l'enregistrement est la place : c'est l'élément `Touch(n)` de la carte (§4). Un début de toucher de plus que les places est refusé et compté (`Written::TouchPointsFull`, `touch_points_full` par producteur, lu par `input.status`) ; la suite d'un doigt inconnu est jetée et comptée à part (`Written::UnknownFinger`, `touch_unknown_finger`, point 49). La table des places est à l'anneau, qui n'a qu'un écrivain ; elle est réservée à son ouverture : `input.touch.max_points` paires (appareil, doigt du système). Coût : au plus `input.touch.max_points` comparaisons par toucher, sur le fil du producteur, dans des lignes à lui. Un doigt injecté donne directement sa place (`code` sous `input.touch.max_points`, sinon `input.unknown_code`). Essai `touch_fingers_bounded_and_counted`. | §3.9, §4, §6, §9 |
| 7 | **Rien ne se perd sans trace, et seuls les relâchés de la perte du focus portent une fenêtre** (majeur 6, mineur 4). Un événement refusé pour son appareil (périmé) ou pour son élément (au-delà de la case, point 9) n'est écrit nulle part, et se compte par producteur (`stale_device`, `unknown_code`), comme `touch_points_full` (point 6) et `time_raised` (point 4) ; `input.status` les lit. Les relâchés de `focus_lost` portent la fenêtre qui perd le focus. Ceux d'un retrait et de la resynchronisation après un débordement portent `NO_WINDOW` : l'appareil part, ou le tableau ne garde pas la fenêtre d'un appui. `ProducerRing::detach` ne reçoit pas de fenêtre (signature du bloc du point 16), et ni l'anneau ni la frontière ne gardent la fenêtre d'une case : ce serait une écriture de plus par enregistrement pour une valeur que rien ne lit. Les `Cancel` synthétiques des doigts (point 25) suivent la même règle. La carte ne route rien par la fenêtre, et ces relâchés ne servent que l'état. | §3.9, §9 (`input.status`) |
| 8 | **Deux injections sur la même touche : la frontière remet le tableau d'accord avec la file** (majeur 7, P10 ; précise §3.9 « Qui écrit la case d'un appareil »). **L'écrivain d'un appel** fait, dans cet ordre : `injections_in_flight` + 1 et la réservation des numéros de l'appel, une fois pour l'appel ; puis, pour chaque injection : l'écriture dans la file ; si elle passe, `injections_accepted` + 1, puis la case de l'appareil injecté (bits tenus par « ou » et « et », axe par mot unique, sommes par addition, comme aujourd'hui) ; enfin, l'appel fini, quel que soit son chemin, `injections_in_flight` − 1, une fois pour l'appel (point 84). Ordre mémoire : chaque écriture des deux comptes (`injections_in_flight` + 1 et − 1, `injections_accepted` + 1) est en libération ; la frontière les lit en acquisition, `injections_in_flight` d'abord, puis `injections_accepted`. Une injection refusée (file pleine) ne touche donc jamais la case. **La frontière**, seul lecteur de la file, tient ce que les enregistrements injectés ont dit : les bits tenus (ceux du filtre des fronts, qu'elle tient déjà) et la dernière valeur de chaque axe des cases injectées (un miroir réservé de `input.inject.devices` × `AXIS_CODES` mots). **À chaque pas où elle a pris au moins un enregistrement de la file**, et au pas qui suit une correction reportée, elle lit `injections_in_flight`, puis `injections_accepted`. Si le premier vaut zéro et que le second égale le nombre d'enregistrements de la file qu'elle a remis ou jetés depuis l'allumage (un compte à elle), elle compare les cases injectées (bits tenus et axes) à ce que les enregistrements ont dit, et corrige chaque différence par un « ou », un « et » ou une écriture atomiques. Sinon, elle reporte la correction au pas suivant (un booléen à elle). Une tête tirée de la file mais datée après l'instant de la frontière (un rejeu par `at_ns`) n'est pas comptée : la correction attend sa remise, et chaque pas de cette attente paie les deux lectures en acquisition. La compter à sa sortie de la file ferait défaire par la correction une injection finie, dont la case est écrite et l'enregistrement pas encore remis. Une injection datée en avance écrit sa case dès qu'elle passe la file : le tableau la montre avant que la frontière remette son enregistrement. Les sommes ne se corrigent pas : l'addition ne dépend pas de l'ordre. **Ce qui est garanti** : le bit tenu et l'axe d'un appareil injecté rejoignent l'ordre de la file au plus un pas après la fin de l'appel qui l'a écrite et la remise de sa dernière injection (point 84). L'image ne voit donc jamais une touche tenue que la simulation a relâchée au-delà de ce pas. Une injection finie avant que la frontière lise les deux comptes n'est jamais défaite : si son enregistrement n'a pas été pris, le second compte le dit, et la correction attend. Une injection qui commence après cette lecture, même finie avant l'écriture de la correction, peut être défaite pendant un pas, jusqu'à ce que la frontière prenne son enregistrement. La lecture du début de l'image voit donc l'injection dès que sa case est écrite, sauf si l'injection commence pendant la correction même : elle la manque alors pendant un pas au plus, jusqu'à ce que la frontière prenne son enregistrement. **Coût** : quand rien n'est injecté, une lecture en acquisition de `injections_accepted` par pas à la frontière, et aucun accès à la file (point 81). Par appel, deux opérations atomiques sur `injections_in_flight` et une réservation des numéros (point 84) ; par injection, une opération atomique (`injections_accepted` + 1) ; sur le fil qui sert la commande, hors de l'image. À un pas qui a pris une injection : deux lectures, et la comparaison de `input.inject.devices` × (`BUTTON_CODES` ÷ 64 + `AXIS_CODES`) mots. Essai `concurrent_injections_agree_within_one_step` : deux fils, la même touche, les ordres de la course écrits un à un ; et essai `finished_injection_is_never_undone` : un seul fil, dont l'injection finit entre la prise de la file et la lecture des comptes ; il éprouve aussi une tête tirée de la file et datée après l'instant de la frontière, que la correction attend (la faute posée : compter l'enregistrement à sa sortie de la file). | §3.9, §3.10, §6 |
| 9 | **La forme d'une case d'appareil : deux constantes de format** (A1). `BUTTON_CODES` = 512 codes de boutons et `AXIS_CODES` = 16 axes, dans `record.rs` de `t3dd_input`, `Fixed (format)`. Ils forment l'espace des codes d'un enregistrement, **commun à tous les genres d'appareils** : un appareil injecté joue tous les genres, donc une touche et un bouton de souris n'ont jamais le même code. **512** : les touches physiques d'un clavier complet (la page clavier de HID s'arrête à 0xE7, ses huit touches de modification comprises, K1), plus les boutons de souris et de manette nommés par position, avec la marge des périphériques adaptés ; 512 bits tenus font huit mots, soit 64 octets par case ; chaque case est alignée sur `CACHE_ALIGNMENT_BYTES` de `t3dd_alloc`, fixé à la compilation et vérifié contre la ligne lue au démarrage ; rien ici ne suppose une taille. **16** : deux manches et deux gâchettes (6 axes) et les huit axes d'un manche de vol HID, avec de la marge ; les manches de vol n'ont pas de chemin en P2, et un axe au-delà se refuse. La table des éléments d'`entrees-L2` (`PhysicalKey`, boutons par position, axes) range ses codes sous ces deux bornes, ce que la compilation vérifie (`element_codes_fit_the_board`). Un code au-delà est refusé et compté par producteur (`input.unknown_code`, point 7). Ce n'est pas un réglage : un projet ne peut pas baisser la borne sous les codes qu'émet un vrai clavier. `BoardShape` garde ses trois champs (les essais prennent de petites formes) ; le module passe `input.devices.max` + `input.inject.devices` cases et les deux constantes. | §3.9, §9 (constantes) |
| 10 | **Les appareils injectés : combien, qui les ouvre, et le refus d'un appareil inconnu** (A2). Le module ouvre, à sa préparation, avec la porte d'injection, `input.inject.devices` appareils injectés : `injected-0` à `injected-<n − 1>`, de genre `Injected` et de chemin `Injection`. Ils vivent avec le module, et `input.device.list` les montre. La table des appareils a `input.devices.max` + `input.inject.devices` cases : les appareils réels n'en perdent aucune. `input.event.simulate { device? }` ne nomme qu'un appareil **injecté**, jamais un appareil réel, dont les axes n'ont qu'un écrivain (§3.9) ; sans `device`, c'est le premier. Un identifiant périmé, ou qui n'est pas un appareil injecté, est refusé `input.unknown_device`, avec le message « cet appareil n'existe plus, ou n'est pas un appareil injecté ; `input.device.list` dit lesquels ». Même refus pour `input.device.get { id }` et `input.state.get { device }` sur un identifiant périmé. Coût du contrôle : deux lectures (le mot de la case, sa description) par événement injecté, hors de l'image. Deux joueurs locaux injectés prennent deux appareils, donc deux sources (`two_local_players_two_sources`, `entrees-L2`). Le réglage neuf `input.inject.devices` est déclaré au point 18. | §3.9, §3.10, §9 |
| 11 | **Le toucher et le texte s'injectent** (A3, mineur 8). PIL-13 veut que chaque action d'un joueur s'injecte par le chemin de l'entrée réelle. Arguments neufs de chaque événement de `input.event.simulate` : `phase?` (`start`, `move`, `end`, `cancel`) et `pressure?` (0 à 1) pour `kind = touch`, dont `code` est la place du doigt et `value` la position ; `text?` (une chaîne) pour `kind = text`. La commande coupe un texte injecté aux limites de caractère (point 5) et pousse chaque morceau comme un événement à part : une vérification, puis une écriture par morceau, à la porte d'injection, interne à la crate (point 73), et un enregistrement par morceau. Chaque morceau compte pour un événement de `input.inject.max_events`. Un morceau injecté est un texte entier, sans `TEXT_CONTINUES` (point 24) : un texte injecté est une suite de frappes. À la file pleine, le morceau qui ne tient pas et les événements qui le suivent dans l'appel ne sont pas injectés : la réponse dit ceux qui sont passés (`accepted`, `injections`) et porte l'avertissement `input.ring_full`, ou bien elle est `unchanged`, avec le même avertissement, si rien n'est passé ; ceux qui sont passés sont des frappes complètes, jamais un texte qui attend sa fin. Deux écrivains qui injectent un texte sur le même appareil au même moment voient leurs morceaux mêlés, comme deux personnes au même clavier ; deux appareils injectés les séparent. **Refus nommés neufs** : `input.missing_argument` (« le genre `touch` demande `phase` ; le genre `text` demande un `text` non vide », avec le nom de l'argument) ; `input.text_too_long` (« ce texte demande plus de morceaux que `input.inject.max_events` ; coupez-le en plusieurs appels ; ou bien un morceau donné seul à la porte d'injection dépasse `TEXT_PIECE_BYTES` octets ») ; `input.kind_not_injectable` (« le branchement et le retrait ne s'injectent pas : les appareils injectés sont ouverts par le module, `input.inject.devices` »). `input.unknown_code` ne dit plus que « un élément au-delà de la case » (`BUTTON_CODES`, `AXIS_CODES`, places des doigts). Le toucher injecté n'avance aucune case, puisque le tableau ne garde pas de toucher (§3.9) : il suit la file comme le reste. | §3.10, §9 (`input.event.simulate`, codes) |
| 12 | **La place du kit d'une console, et l'ordre des producteurs** (majeur 8, P7 ; précise §3.20 et DEC-148 point 4). `ProducerKind` et `InputPath` restent des énumérations fermées, sans générique, avec **une place pour le kit** : `ProducerKind::Platform(n)`, n plus petit que le nombre de fabricants que l'hôte donne, et `InputPath::Platform`. Le nombre de ces places est celui des fabricants donnés, sans valeur écrite ; le numéro 5 + n tient dans l'octet du producteur de la description d'une case, et `ProducerKind::platform(n)` se construit vérifié (point 29). Les comptes de chaque producteur sont réservés à l'allumage du module ; un anneau n'est réservé que si son producteur s'ouvre, et la frontière ne parcourt que les anneaux ouverts. Le kit fournit, pour chaque producteur, un fabricant `InputProducerMaker`, un trait objet appelé à froid : `make()` à chaque vie du fil, `path_name()` lu une fois et montré par `input.status` et `input.device.list`. Le module reçoit ces fabricants de l'hôte à sa construction (liste vide hors d'une console ; demandé à `core.md`, point 20) et ouvre chacun sur son fil (`ModuleOpener::spawn_dedicated_indexed`, `t3dd-input-platform-<n>`, rôle `Peripheral`, `CoreOccupancy::Sleeping`). **L'ordre des producteurs**, qui départage deux heures égales à la frontière, est un format : `Window` (0) < `GameController` (1) < `Pads` (2) < `Raw` (3) < `Injection` (4) < `Platform(n)` (5 + n). Le jeu de conformité joue un producteur `Platform(0)` : essai `platform_producer_plugs_in_without_engine_change`. | §3.10, §3.20, §4, §9 (constantes) |
| 13 | **Le jeu de conformité des producteurs, et l'anneau prêté à chaque vie du fil** (P8, mineurs 7 et 10). **Contrat** : `ProducerHarness` a trois méthodes : `producer()` rend un producteur neuf ; `play(step)` fait faire un pas à la source d'essai ; `taken()` dit combien de pas le producteur a pris. `check_producer(harness, setup, scheduler: &Scheduler)` fait tourner le producteur sur un fil dédié de cet ordonnanceur (rôle `Peripheral`), jamais sur un fil à lui. Chaque attente (les pas pris, la fin du fil à son arrêt) est bornée en **nombre de regards** (`ConformanceSetup::patience`, donné par l'appelant), jamais en durée, et finit en échec nommé. **L'anneau d'un producteur vit avec le module, pas avec le fil.** Il est prêté à chaque vie du fil par une place d'une case (la file bornée de `core.md`, de capacité 1, interne à la crate). Le corps du fil le prend en partant et le rend en finissant, par une garde qui le rend aussi quand le producteur panique. Un fil arrêté puis relancé (gilrs sous Windows, `entrees-L3` ; un kit) retrouve son anneau, ses comptes et sa table de doigts ; `InputRings::open_producer` n'est appelé qu'une fois par producteur et par vie du module. Le même principe vaut pour l'anneau du producteur `Window`, prêté au module `window` pour sa vie ; la remise est écrite par `core.md` amendement 25 points 131 et 132 (amendement 7 point 1 de ce design). Coût : deux opérations de la file à chaque démarrage et à chaque fin de fil ; rien par événement. Essai `ring_lent_to_each_life_of_its_thread`. | §3.9, §3.20, §5 |
| 14 | **La forme compacte d'un appareil, et le moment où un retrait se confirme** (P4, mineur 3). **Format** : le champ `device` d'un enregistrement porte la case sur ses 16 bits bas, et les 16 bits bas de la génération au-dessus (`COMPACT_SLOT_BITS`, interne à la crate) ; la borne de `input.devices.max` + `input.inject.devices` tient sous 2¹⁶. **Invariant** : une case n'est reprise qu'après la confirmation de son retrait, avec une génération neuve. Un enregistrement de l'ancienne génération encore dans un anneau est jeté par la frontière, et compté (`DrainReport::dropped`). **La confirmation** se fait à la frontière, au nœud 1 de la piste des entrées, quand elle remet l'enregistrement de retrait. Si cet enregistrement n'a pas tenu dans l'anneau (le producteur a posé la marque « retrait perdu » avant de compter le débordement), la resynchronisation de cette même frontière confirme le retrait sans l'attendre. `input.device.removed` part au point de service suivant, depuis le compte des confirmations. | §3.9 |
| 15 | **La disposition de la charge, par genre** (P6 ; format ; nombres en petit-boutiste). `Key`, `Button` : octet 0, qui vaut 1 appuyé et 0 relâché. `Axis` : un `f32` à l'octet 0. `Relative`, `Wheel` : deux `f64`, aux octets 0 et 8. `Touch` : la position en pixels de la fenêtre, deux `f64` aux octets 0 et 8 ; la pression, un `f32` à l'octet 16 ; la phase à l'octet 20 ; à l'octet 21, 1 quand la pression est donnée ; le code est la place du doigt (point 6). `Text` : jusqu'à 35 octets d'UTF-8, aux octets 0 à 34, et leur nombre à l'octet 35 (point 5). `Attach`, `Detach` : rien. Dans le tableau du §3.9, la cellule de la charge « ou position et longueur d'un texte dans l'anneau de texte » devient « ou un morceau de texte et sa longueur », et sa raison « un texte vit à part » devient « un texte long se coupe en morceaux ». | §3.9 |
| 16 | **§4** : les signatures de `t3dd_input` du « Bloc du point 16 », sous cette table, données en entier, remplacent les lignes `InputRecord`, `ProducerRing`, `InputProducer` et `PadPoller` ; les deux lignes d'`InjectionPort` du §4 sont retirées, la porte est interne à la crate (point 73). S'ajoutent : `ProducerKind`, `InputPath`, `Written`, `Released`, `InputProducerMaker`, et les lignes du point 73, `BUTTON_CODES`, `AXIS_CODES`, `TEXT_PIECE_BYTES`, `ProducerKind::platform`. Dans le paragraphe qui suit le bloc, « `AttachedThread`, `Scheduler`, `StopToken` d'`ordonnanceur.md` » devient « `AttachedThread`, `Scheduler`, `DedicatedContext` d'`ordonnanceur.md` ». Les écrivains du tableau et de la table, `InputShared` et `InputRings` restent à la crate (publics jusqu'à `entrees-L2`, qui les rend internes quand son échantillonneur appelle `drain`, point 76) : seul ce bloc sert un producteur hors de la crate (la fenêtre, le kit d'une console ; majeur 4). | §4 |
| 17 | **§6, mémoire.** (a) La ligne « anneau de texte » est retirée. La ligne « anneaux d'entrée » ajoute : « un texte en morceaux de 35 octets dans les enregistrements (§3.9) ». (b) Trois lignes neuves. « places des doigts » : `input.touch.max_points` paires (appareil, doigt du système) par anneau qui écrit des touchers, réservées à l'ouverture de l'anneau ; durée de vie : le module ; au plus `input.touch.max_points` comparaisons par toucher. « cases branchées d'un anneau » : un mot de bits de `input.devices.max` bits par anneau, réservé à l'ouverture ; le module ; lu seulement à la perte du focus et à une bascule. « miroir des axes injectés » : `input.inject.devices` × `AXIS_CODES` mots, à la frontière, réservé ; le module ; écrit à chaque axe injecté remis, lu à la correction (point 8). (c) « cases des appareils » et « table des appareils » : `input.devices.max` + `input.inject.devices` cases. | §6 |
| 18 | **§9, réglages, constantes, commandes.** (a) **Retiré** : `input.text_ring_bytes` (point 5). (b) **Neuf** : `input.inject.devices` — entier ; défaut 4 ; `reasoning` : quatre joueurs locaux, chacun sa source injectée, pour qu'un agent joue chacun (la raison de `input.devices.max`) ; bornes 1 à 64 ; unité appareils ; portée global ; sources « projet, plateforme, utilisateur, session » ; `writer = author` ; `machine = none` ; prise d'effet : rechargement (module) ; par niveau de rendu : —. (c) `input.touch.max_points`, sa raison devient : « dix doigts, et la marge des tablettes ; les places sont réservées à l'ouverture de chaque anneau qui écrit des touchers ; un doigt de plus est refusé et compté (§3.9) ». (d) `input.devices.max`, sa raison est complétée : « les appareils injectés ont leurs cases en plus (`input.inject.devices`) ». (e) **Constantes neuves**, au tableau « Constantes gardées en dur » : `BUTTON_CODES` (512) et `AXIS_CODES` (16), identifiants de format (l'espace des codes d'un enregistrement, commun à tous les genres, §3.9) ; `TEXT_PIECE_BYTES` (35), identifiant de format (la charge moins l'octet de la longueur). (f) `input.event.simulate` : arguments « `events` (au plus `input.inject.max_events` par appel, un texte comptant un événement par morceau) : pour chacun `kind`, `code`, `value`, `device?`, `window?`, `at_ns?`, `phase?`, `pressure?`, `text?` » ; refus « `command.limit_exceeded`, `input.unknown_code`, `input.unknown_device`, `input.kind_not_injectable`, `input.missing_argument`, `input.text_too_long` ». Avertissement : `input.ring_full` (point 63). (g) `input.status`, dans ce qu'il rend, « producteurs (état, places libres, débordements, source d'heure, heures refusées) » devient « producteurs (état, nom du chemin d'un kit, places libres, débordements, source d'heure, heures refusées, heures relevées, événements refusés pour leur appareil ou leur élément, doigts au-delà des places) ». (h) `input.device.get` et `input.state.get` : refus `input.unknown_device`. (i) `input.device.list` : le chemin devient « (winit, entrées brutes, gilrs, XInput, GameController, injection, kit de la plateforme et son nom) ». (j) **Comptes** : 96 réglages (33 `input.*` : un retiré, deux neufs), 12 constantes au lieu de 9, 38 commandes. Le point 90 les porte à 98 réglages, dont 35 `input.*`, plus une constante de format interne à la crate (`AXIS_VALUE_MOST`). | §9 |
| 19 | **§12, la liste des essais de `t3dd_input`.** S'ajoutent, au lot `entrees-L1` : `focus_loss_releases_every_held_button`, `producer_time_never_goes_back`, `text_cut_in_pieces_at_char_boundaries`, `touch_fingers_bounded_and_counted`, `concurrent_injections_agree_within_one_step`, `injected_touch_and_text_take_the_real_path`, `unknown_device_refused_by_name`, `ring_lent_to_each_life_of_its_thread`, `platform_producer_plugs_in_without_engine_change` ; au lot `entrees-L2` : `element_codes_fit_the_board` ; à `t3dd_platform`, lot `fenetre-L1` : `winit_synthetic_keys_are_ignored`. `input_path_allocates_nothing` couvre aussi l'écriture d'un axe, un retrait, la resynchronisation après un débordement, `focus_lost`, un texte en morceaux et la correction des cases injectées (mineur 9). | §12 |
| 20 | **§13.6, une demande de plus à `core.md`**, à servir par un amendement de `core.md` ; aucune console en P2, donc rien ne bloque. L'hôte donne au module `input`, à sa construction, la liste des fabricants de producteurs de la plateforme (`&'static [&'static dyn InputProducerMaker]`, par `InputModule::new`, une valeur statique comme `MODULE`, au plus 251, la borne de l'octet du producteur, vide hors d'une console), comme la façade donne `WindowBackend` à `WindowPump`. Les deux besoins déjà servis (l'anneau du producteur `Window` remis au module `window` et rendu à son arrêt : `core.md` amendement 25 points 131 et 132 ; une heure au point de service : point 134) sont à l'amendement 7 de ce design. | §13.6 |
| 21 | **§3.2, sources neuves** (consultées le 2026-11-29). **W9** : docs.rs, `WindowEvent` et `Touch` de `winit` 0.30.13. `KeyboardInput.is_synthetic` : des appuis synthétiques pour les touches tenues quand une fenêtre prend le focus, des relâchés quand elle le perd, « seulement sous X11 et Windows » ; `Touch.id` est un `u64`, qu'un doigt neuf peut reprendre après la fin du précédent. https://docs.rs/winit/0.30.13/winit/event/enum.WindowEvent.html et https://docs.rs/winit/0.30.13/winit/event/struct.Touch.html. **K1** : la liste des usages HID de NetBSD : la page clavier (0x07) va jusqu'à 0xE7, les huit touches de modification étant 0xE0 à 0xE7. https://nxr.netbsd.org/xref/src/lib/libusbhid/usb_hid_usages | §3.2 |
| 22 | **Ce qui bouge face au design validé**, en entier : (a) un réglage retiré (`input.text_ring_bytes`) et deux neufs (`input.inject.devices`, `input.background`) : 96 réglages, dont 33 `input.*` ; (b) trois constantes de format neuves (12 au lieu de 9) ; (c) cinq codes de refus neufs (`input.unknown_device`, `input.kind_not_injectable`, `input.missing_argument`, `input.text_too_long`, `input.too_many_platform_producers`), trois arguments neufs de `input.event.simulate`, aucune commande neuve (38) ; (d) au §4 : `InputProducer::run` reçoit `&DedicatedContext` et plus le tableau ; ce design ne nomme plus `StopToken` ; `ProducerRing` gagne `focus_lost` et `served_natively` ; `touch` reçoit le doigt du système ; l'anneau de texte part ; un trait objet neuf, `InputProducerMaker` ; `PadPoller::poll` sans tableau ; (e) un fil possible de plus par producteur d'un kit (`t3dd-input-platform-<n>`), aucun en P2 ; (f) vingt-deux essais neufs ; (g) une demande neuve à `core.md` (point 20), une ligne pour `ordonnanceur.md` (amendement 30 point 19) et une pour `frame.md` (amendement 20 point 191) ; (h) sources neuves W9 et K1 ; (i) aucun lot neuf, aucune dépendance neuve, aucun `unsafe`, aucune question au mainteneur, aucun chiffre mesuré. | toutes les sections citées |
| 23 | **Seuls les relâchés de la perte du focus portent une fenêtre** (majeur 4 de la conformité de l'amendement 8 ; **confirme** le point 7). Dans le point 7, remplacer « les relâchés synthétiques gardent leur fenêtre quand elle est connue » par « seuls les relâchés de la perte du focus portent une fenêtre ». À la fin de la phrase « Ceux d'un retrait et de la resynchronisation après un débordement portent `NO_WINDOW` : l'appareil part, ou le tableau ne garde pas la fenêtre d'un appui. », ajouter : « `ProducerRing::detach` ne reçoit pas de fenêtre (signature du bloc du point 16), et ni l'anneau ni la frontière ne gardent la fenêtre d'une case : ce serait une écriture de plus par enregistrement pour une valeur que rien ne lit. Les `Cancel` synthétiques des doigts (point 25) suivent la même règle. » Pour le code : défaire `df526b5a` (le paramètre `window` de `detach` et le tableau des fenêtres de la frontière), dans les retouches du premier temps. | §3.9, amendement 8 point 7 |
| 24 | **La fin d'un texte en morceaux** (mineur 3). Dans le point 5, remplacer « et le lecteur les met bout à bout. » par « et le lecteur les met bout à bout. Tous les morceaux d'un texte sauf le dernier portent le drapeau `TEXT_CONTINUES` (le bit 5 de `RecordFlags`, libre) : un lecteur qui veut le texte entier (un champ qui valide une saisie) sait où il finit, même quand une frontière le coupe entre deux pas ; un lecteur qui prend le texte au fil n'en a pas besoin. Un producteur écrit un texte entier ou le compte entier (suite du point 5), donc le dernier morceau vient toujours. Coût : nul, un bit d'un octet déjà écrit. » Essai : `text_cut_in_pieces_at_char_boundaries` vérifie aussi le drapeau. Lot : `entrees-L1`, premier temps. | §3.9, §4, amendement 8 point 5 |
| 25 | **Les places des doigts sont toujours rendues** (mineur 5). Dans le point 6, remplacer « et la rend à la fin ou à l'annulation. » par « et la rend quand il reçoit la fin ou l'annulation, que l'enregistrement tienne ou non dans l'anneau. `focus_lost` et `detach` écrivent un `Cancel` synthétique, marqué `SYNTHETIC`, pour chaque doigt encore posé (de tous les appareils de l'anneau pour `focus_lost`, de l'appareil qui part pour `detach`), et rendent sa place ; la resynchronisation après un débordement ne touche pas aux places. Coût : à la perte du focus et au retrait seulement, un parcours des `input.touch.max_points` places, locales à l'anneau. » Essai : `touch_fingers_bounded_and_counted` vérifie aussi les places rendues par `focus_lost` et `detach`. Lot : `entrees-L1`, premier temps. | §3.9, amendement 8 point 6 |
| 26 | **Le focus du processus, sur toutes les plateformes** (majeur 2 ; **précise** les points 1 et 2, et §3.9 « La souris brute »). **Règle**, avec le réglage neuf `input.background` (`ignore` par défaut, ou `keep`). Quand le processus perd le focus : (1) chaque anneau relâche ses boutons tenus, remet au repos les axes de ses appareils et annule ses doigts posés (`focus_lost`, que tous les producteurs appellent désormais, sous `input.focus_loss.release`) ; (2) avec `ignore`, et tant que le focus n'est pas revenu, aucun producteur n'écrit d'appui, d'axe, de mouvement, de molette, de toucher ni de texte, mais un relâché passe toujours. Aucune touche ne reste donc tenue, et aucune touche tapée pour une autre application n'arrive au jeu. Avec `keep`, (2) ne vaut pas : c'est pour un outil, ou un jeu joué à la manette sur un second écran. **Qui sait le focus, et ce que paie chacun.** Le fil principal le sait par l'avis de focus de winit, et lui seul écrit le bit du focus du mot « les appuis sont acceptés », par `ProducerRing::set_process_focus`, d'après sa table des fenêtres (point 44) ; à la perte du focus d'une fenêtre, il appelle ensuite `focus_lost` sur l'anneau `Window`, qui rend le mot dans `Released::accepts_presses`. Les anneaux du fil principal (fenêtre, GameController) gardent ce booléen dans une variable du fil : aucune opération atomique par événement. Le fil des entrées brutes (Windows) teste le code d'avant-plan que porte chaque entrée brute (`RIM_INPUT` ou `RIM_INPUTSINK`, le champ `wParam` de son en-tête, R1), un champ déjà lu : rien de plus par événement. À la perte du focus, le fil principal lui poste un message (sa boucle attend déjà ses messages, FW2) ; s'il lit alors le mot encore faux, il appelle `focus_lost` sur son anneau et ne lit plus XInput. Au retour, sa première lecture de XInput reprend l'état sans écrire d'appui. gilrs (`t3dd-input-pad`) et le producteur d'un kit lisent `ProducerRing::accepts_presses()` : une lecture relâchée par événement, d'un mot qui ne s'écrit qu'aux changements de focus. Quand ils voient le mot tomber, ils appellent eux-mêmes `focus_lost` sur leur anneau, une fois par perte (un booléen à eux) ; un kit qui sait le focus par sa plateforme l'appelle dès qu'il le sait ; aucun d'eux n'écrit le mot (point 44). gilrs ne pouvant pas être réveillé (G1), sa remise à zéro tombe à son premier événement ou à son réveil, au plus `input.pad.idle_wait_ms` après la perte du focus. C'est un **écart, dit au §13.1** : un manche tenu immobile garde sa valeur jusque-là ; ce qui le lève : une attente que l'on peut interrompre, pas en P2. Que GameController livre ou non des événements de manette en arrière-plan n'est pas vérifié ici, et la règle n'en dépend pas. **Pourquoi** : Unity fait de même par défaut (il remet à zéro puis coupe les appareils à la perte du focus, U1). La réception en arrière-plan du §3.9 (S31) est gardée : c'est elle qui livre le vrai relâché d'une touche lâchée hors du jeu. **Lots** : le mot à deux bits, `set_process_focus`, `accepts_presses` et `focus_lost` étendu (axes, doigts) vont à `entrees-L1`, premier temps ; l'appel de `set_process_focus` d'après la table des fenêtres, et le booléen du fil principal, à `fenetre-L1` ; la règle de gilrs à `entrees-L3` ; les entrées brutes, XInput et GameController à `entrees-L4`. **Essais** : `background_presses_dropped_releases_kept` (`entrees-L1`, au jeu de conformité des producteurs : un producteur joué sans le focus, le mot « les appuis sont acceptés » tombé, n'écrit aucun appui, aucun axe, aucun mouvement, et ses relâchés passent ; l'anneau ne filtre rien, c'est le producteur qui filtre, et toute réalisation, celle d'un kit comprise, joue cet essai), `pad_rests_when_focus_is_lost` (`entrees-L3`), `raw_background_input_writes_no_press` (`entrees-L4`, CI de Windows) ; `focus_loss_releases_held_keys` (`fenetre-L1`) vérifie aussi qu'aucun appui n'est écrit sans le focus. | §3.9, §3.10, §4, §6, §9, §12, §13.1, §14 |
| 27 | **Une injection finie n'est jamais défaite** (majeur 1 ; **corrige** le point 8). Dans le point 8 : (a) remplacer « si elle passe, la case de l'appareil injecté » par « si elle passe, `injections_accepted` + 1, puis la case de l'appareil injecté » ; (b) remplacer « elle lit `injections_in_flight`. À zéro, elle compare » par « elle lit `injections_in_flight`, puis `injections_accepted`. Si le premier vaut zéro et que le second égale le nombre d'enregistrements qu'elle a pris de la file depuis l'allumage (un compte à elle), elle compare » ; (c) remplacer « La lecture du début de l'image voit l'injection tout de suite, sauf dans une course entre une injection en vol et la correction, et alors pendant un pas au plus. » par « Une injection finie n'est jamais défaite : si elle a fini sans que la frontière ait pris son enregistrement, le second compte le dit, et la correction attend. La lecture du début de l'image voit donc l'injection dès que sa case est écrite, sauf si l'injection commence pendant la correction même : elle la manque alors pendant un pas au plus, jusqu'à ce que la frontière prenne son enregistrement. » ; (d) remplacer « Par injection, deux opérations atomiques de plus sur le fil qui sert la commande, hors de l'image. À un pas qui a pris une injection : une lecture, et la comparaison » par « Par injection, trois opérations atomiques de plus sur le fil qui sert la commande, hors de l'image. À un pas qui a pris une injection : deux lectures, et la comparaison » ; (e) remplacer « les ordres de la course écrits un à un. » par « les ordres de la course écrits un à un ; et essai `finished_injection_is_never_undone` : un seul fil, dont l'injection finit entre la prise de la file et la lecture des comptes. ». Rien ne change quand rien n'est injecté. Lot : `entrees-L1`, second temps. | §3.9, §3.10, §12, amendement 8 point 8 |
| 28 | **Un texte injecté est une suite de frappes complètes** (majeur 3 ; **corrige** le point 11 et le bloc du point 16). Dans le point 11, remplacer « Un texte injecté se coupe en morceaux comme un texte réel (point 5), et chaque morceau compte pour un événement de `input.inject.max_events`. La file pleine refuse les morceaux qui ne tiennent pas, et la réponse dit combien sont passés, comme pour tout appel. » par « La commande coupe un texte injecté aux limites de caractère (point 5) et pousse chaque morceau comme un événement à part : un appel de `InjectionPort::push` par morceau, et un enregistrement par appel. Chaque morceau compte pour un événement de `input.inject.max_events`. Un morceau injecté est un texte entier, sans `TEXT_CONTINUES` (point 24) : un texte injecté est une suite de frappes. La file pleine refuse les morceaux qui ne tiennent pas, et la réponse dit combien sont passés, comme pour tout appel ; ceux qui sont passés sont des frappes complètes, jamais un texte qui attend sa fin. » Dans le bloc du point 16, remplacer « never waits; queue, then slot, between two counts of injections in flight » par « never waits; one record per call (a text of at most TEXT_PIECE_BYTES, cut by the command); queue, then slot, counted (§3.9) ». La raison : la file d'injection ne réserve pas plusieurs places d'un coup, si bien qu'un texte en plusieurs morceaux pourrait y rester sans fin. Coût : aucun de plus. Lot : `entrees-L1`, second temps. | §3.10, §4, §9, amendement 8 points 11 et 16 |
| 29 | **Plus de `PLATFORM_PRODUCERS` : un kit a autant de producteurs que de fabricants donnés par l'hôte** (mineur 6 ; aucune valeur écrite). Les comptes par producteur sont réservés à l'allumage du module pour 5 + n producteurs, n étant le nombre de fabricants reçus (hors de l'image). La seule borne est celle du format : les producteurs du kit portent les numéros 5 à 4 + n, et le dernier tient dans l'octet du producteur d'une description : n vaut au plus 251 (numéros 5 à 255), et l'indice d'un producteur du kit, de 0 à n − 1, au plus 250. Au-delà, la préparation du module refuse par son nom, avec le code neuf `input.too_many_platform_producers` (« l'hôte donne plus de 251 producteurs de plateforme ; un octet les numérote »). `ProducerKind::platform(n) -> Option<ProducerKind>` se construit vérifié. Remplacements : dans le point 12, « n de 0 à `PLATFORM_PRODUCERS` − 1 » par « n plus petit que le nombre de fabricants que l'hôte donne » ; dans le point 12, « `PLATFORM_PRODUCERS` = 4, `Fixed (format)` : un kit peut lire ses appareils sur quatre fils au plus (manettes ; clavier et souris ; toucher ; capteurs), et le numéro tient dans l'octet du producteur de la description d'une case. » par « Le nombre de ces places est celui des fabricants que l'hôte donne, sans valeur écrite ; le numéro 5 + n tient dans l'octet du producteur de la description d'une case, et `ProducerKind::platform(n)` se construit vérifié. » ; dans le point 12, « Un anneau n'est réservé que si son producteur s'ouvre : une place vide coûte un bloc de comptes (une ligne de cache) et rien à la frontière, qui ne parcourt que les anneaux ouverts. » par « Les comptes de chaque producteur sont réservés à l'allumage du module ; un anneau n'est réservé que si son producteur s'ouvre, et la frontière ne parcourt que les anneaux ouverts. » ; dans le point 16, « `TEXT_PIECE_BYTES`, `PLATFORM_PRODUCERS` » par « `TEXT_PIECE_BYTES`, `ProducerKind::platform` » ; dans le point 18 (e), retirer « ; `PLATFORM_PRODUCERS` (4), identifiant de format (le numéro tient dans l'octet du producteur d'une description ; un amendement le relève) » ; dans le point 20, « au plus `PLATFORM_PRODUCERS`, vide hors d'une console » par « au plus 251, la borne de l'octet du producteur, vide hors d'une console » ; dans le bloc du point 16, retirer la ligne qui contient « pub const PLATFORM_PRODUCERS ». Lot : `entrees-L1`, second temps. | §3.20, §4, §9, amendement 8 points 12, 16, 18, 20 |
| 30 | **Rien ne suppose la taille d'une ligne de cache** (mineur 7, DEC-148). Dans le point 9, remplacer « 512 bits tenus font huit mots, une ligne de cache par case. » par « 512 bits tenus font huit mots, soit 64 octets par case ; chaque case est alignée sur l'alignement de cache que le moteur lit au démarrage, jamais sur une taille supposée. ». | §3.9, amendement 8 point 9 |
| 31 | **Renvois et phrases à corriger** (mineurs 1 et 4). Dans le point 3, remplacer « sa `frame.md` amendement 20 point 191 la retire » par « l'amendement 20 de `frame.md`, point 191, la retire ». Dans le point 4 (c), remplacer « (l'ordre de point 12) » par « (l'ordre du point 12) ». Dans le point 4 (b), remplacer « relève l'heure de la tête qu'elle prend de la file à celle de la dernière injection prise » par « relève l'heure de la tête qu'elle prend de la file à celle de la dernière injection prise, dès qu'elle la prend, avant de la comparer aux autres têtes ». Dans le bloc du point 16, remplacer « amendment 7: these lines » par « amendment 8: these lines ». | amendement 8 points 3, 4, 16 |
| 32 | **Ce qui s'ajoute par événement, dit juste** (mineur 2). Dans l'en-tête de l'amendement 8, remplacer « aucun coût de plus par événement » par « aucune écriture atomique, aucune allocation ni aucun verrou de plus par événement (ce qui s'ajoute par événement, une comparaison ou le test d'une valeur locale, et pour gilrs et un kit une lecture relâchée, est dit point par point : points 2, 4 et point 26) ». | en-tête de l'amendement 8 |
| 33 | **Le lot qui émet `input.ring_overflowed`, et la cellule du plan** (mineur 8 ; **le lot qui émet est remplacé par le point 65** : un troisième temps, après `modules-garde`). Dans l'amendement 7, point 2, remplacer « Lot : `entrees-L2` (§14). **Point 3** » par « Lot : `entrees-L1`, second temps, avec le module et son `serve` (§14). **Point 3** ». Dans `docs/plan/P2-lots.md`, cellule `entrees-L1`, remplacer « 1, 3 à 6, 9, 15, 19), par un auteur de relais ; second temps avec le module (points 8, 10 à 13, 18) » par « 1, 3, 4 (a), 5, 6, 7, 9, 15, 19, et points 23 à 25, plus la part d'`entrees-L1` de point 26 ; le point 14 est déjà tenu), par un auteur de relais ; second temps avec le module (points 4 (b), 8, 10 à 13, 18, points 27 à 29, et `input.ring_overflowed` de l'amendement 7 point 2) ». | amendement 7 point 2 ; `P2-lots.md` |
| 34 | **Le bloc du point 16, complété.** (a) Remplacer « pub struct Released { pub released: u32, pub overflowed: u32 } » par « pub struct Released { pub released: u32, pub overflowed: u32, pub accepts_presses: bool } ». (b) Remplacer « nothing when input.focus_loss.release is false » par « releases, rests the axes, cancels the fingers; nothing when input.focus_loss.release is false ». (c) (**remplacé par le point 51 (b)** : `set_process_focus`) Après la ligne qui contient « pub fn focus_lost(&mut self, window: u32, time: EventTime) -> Released; », ajouter les deux lignes : « pub fn focus_gained(&mut self, window: u32);   // the process has the focus again: one atomic store » et « pub fn accepts_presses(&self) -> bool;   // one relaxed load; for a producer off the main thread (gilrs, a kit) ». (d) Après la ligne qui contient « impl InputRecord { pub fn text(&self) -> Option<&str>; } », ajouter : « impl RecordFlags { pub const TEXT_CONTINUES: RecordFlags; }   // bit 5: every piece of a text but its last ». (e) Remplacer « then 5 + n: the order of equal times » par « then 5 + n, n below the makers the host gives (ProducerKind::platform(n) -> Option<ProducerKind>): the order of equal times ». | §4, amendement 8 point 16 |
| 35 | **§9 et §12, comptes.** Réglage neuf, au §9 : `input.background` — choix `ignore`, `keep` ; défaut `ignore` ; `reasoning` : rien de ce qu'on tape pour une autre application n'arrive au jeu, et rien ne reste tenu (le défaut d'Unity, U1) ; bornes — ; unité — ; portée global ; sources « projet, plateforme, utilisateur, session » ; `writer = author` ; `machine = none` ; prise d'effet : `next_boundary` (« immédiat », `reglages.md` §3.10) : le module recalcule le mot « les appuis sont acceptés » au nœud S3 qui reçoit la valeur ; gilrs et un kit, qui lisent le mot, la suivent tout de suite ; les anneaux du fil principal et des entrées brutes, qui gardent le booléen rendu par `focus_lost`, la suivent au changement de focus suivant, parce qu'ils ne lisent le mot qu'aux changements de focus (aucune lecture par événement) ; par niveau de rendu : —. Code neuf : `input.too_many_platform_producers` (point 29). Essais neufs au §12 : `finished_injection_is_never_undone`, `background_presses_dropped_releases_kept` (`entrees-L1`), `pad_rests_when_focus_is_lost` (`entrees-L3`), `raw_background_input_writes_no_press` (`entrees-L4`). Sources neuves au §3.2 (consultées le 2026-11-29) : **R1**, Microsoft Learn, `RAWINPUTHEADER` (le champ `wParam` porte celui de `WM_INPUT`), `WM_INPUT` (`RIM_INPUT` : l'entrée est venue pendant que l'application était au premier plan ; `RIM_INPUTSINK` : quand elle ne l'était pas) et `RAWINPUTDEVICE` (`RIDEV_INPUTSINK`), https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-rawinputheader, https://learn.microsoft.com/en-us/windows/win32/inputdev/wm-input, https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-rawinputdevice ; **U1**, la documentation de l'Input System d'Unity, `InputSettings.BackgroundBehavior` (par défaut `ResetAndDisableNonBackgroundDevices`), https://docs.unity3d.com/Packages/com.unity.inputsystem@1.8/api/UnityEngine.InputSystem.InputSettings.BackgroundBehavior.html. Remplacements : dans le point 18 (j), « 95 réglages (32 `input.*`, un retiré et un neuf), 13 constantes au lieu de 9 » par « 96 réglages (33 `input.*` : un retiré, deux neufs), 12 constantes au lieu de 9 » ; dans le point 22, « toujours 95 réglages, dont 32 `input.*` » par « et `input.background` (point 26) : 96 réglages, dont 33 `input.*` », « (b) quatre constantes de format neuves (13 au lieu de 9) » par « (b) trois constantes de format neuves (12 au lieu de 9) », « (c) quatre codes de refus neufs » par « (c) cinq codes de refus neufs, avec `input.too_many_platform_producers` (point 29) », « (f) onze essais neufs » par « (f) quinze essais neufs », « (h) sources neuves W9 et K1 » par « (h) sources neuves W9, K1, R1 et U1 ». | §3.2, §9, §12, amendement 8 points 18 et 22 |
| 36 | **Les lots du §14** (à la suite des « Lignes de lot du §14 » de l'amendement 8). `entrees-L1`, critère de fin : ajouter `finished_injection_is_never_undone`, `background_presses_dropped_releases_kept`. `fenetre-L1`, contenu : ajouter « ; `set_process_focus` d'après la table des fenêtres à chaque avis de focus (point 44), et aucun appui ni mouvement écrit tant que le processus n'a pas le focus, par un booléen du fil principal (point 26) ». `entrees-L3`, contenu : ajouter « ; la règle du focus pour gilrs (point 26) » ; critère : ajouter `pad_rests_when_focus_is_lost`. `entrees-L4`, contenu : ajouter « ; l'entrée brute d'arrière-plan sans appui (le code d'avant-plan de chaque entrée), le message de perte du focus au fil des entrées brutes, XInput non lu sans le focus (point 26) » ; critère : ajouter `raw_background_input_writes_no_press`. | §14 |
| 37 | (seconde relecture de l'amendement, un majeur ; **précise** le point 26 et le bloc du point 16) (**remplacé par le point 44** : `focus_lost` n'écrit plus le mot) **`focus_lost` pose toujours le mot « les appuis sont acceptés »** d'`InputShared` (le focus, ou `keep`), et le rend toujours dans `Released::accepts_presses`, quel que soit `input.focus_loss.release`. Seuls les relâchés, la remise au repos des axes et l'annulation des doigts dépendent de `input.focus_loss.release` : à `false`, `focus_lost` n'écrit aucun enregistrement, mais le mot est posé, si bien que la règle de `input.background` tient dans les deux cas. Coût : la même écriture atomique par changement de focus | §3.9, §4 |
| 38 | **Les textes accordés en place** (mineur 1). Dans le point 12, remplacer « avec **une place pour le kit** : `ProducerKind::Platform(n)`, n de 0 à `PLATFORM_PRODUCERS` − 1, et `InputPath::Platform`. `PLATFORM_PRODUCERS` = 4, `Fixed (format)` : un kit peut lire ses appareils sur quatre fils au plus (manettes ; clavier et souris ; toucher ; capteurs), et le numéro tient dans l'octet du producteur de la description d'une case. Un anneau n'est réservé que si son producteur s'ouvre : une place vide coûte un bloc de comptes (une ligne de cache) et rien à la frontière, qui ne parcourt que les anneaux ouverts. » par « avec **une place pour le kit** : `ProducerKind::Platform(n)`, n plus petit que le nombre de fabricants que l'hôte donne, et `InputPath::Platform`. Le nombre de ces places est celui des fabricants donnés, sans valeur écrite ; le numéro 5 + n tient dans l'octet du producteur de la description d'une case, et `ProducerKind::platform(n)` se construit vérifié (point 29). Les comptes de chaque producteur sont réservés à l'allumage du module ; un anneau n'est réservé que si son producteur s'ouvre, et la frontière ne parcourt que les anneaux ouverts. ». Dans le point 16, remplacer « `AXIS_CODES`, `TEXT_PIECE_BYTES`, `PLATFORM_PRODUCERS`. Dans le paragraphe » par « `AXIS_CODES`, `TEXT_PIECE_BYTES`, `ProducerKind::platform`. Dans le paragraphe ». Dans le point 18 (e), remplacer « (la charge moins l'octet de la longueur) ; `PLATFORM_PRODUCERS` (4), identifiant de format (le numéro tient dans l'octet du producteur d'une description ; un amendement le relève). (f) » par « (la charge moins l'octet de la longueur). (f) ». Dans le point 18 (j), remplacer « (j) **Comptes** : 95 réglages (32 `input.*`, un retiré et un neuf), 13 constantes au lieu de 9, 38 commandes. » par « (j) **Comptes** : 96 réglages (33 `input.*` : un retiré, deux neufs), 12 constantes au lieu de 9, 38 commandes. ». Dans le point 20, remplacer « (`Vec<Box<dyn InputProducerMaker>>`, au plus `PLATFORM_PRODUCERS`, vide hors d'une console) » par « (`Vec<Box<dyn InputProducerMaker>>`, au plus 251, la borne de l'octet du producteur, vide hors d'une console) ». Dans le point 22, remplacer « (a) un réglage retiré (`input.text_ring_bytes`) et un neuf (`input.inject.devices`) : toujours 95 réglages, dont 32 `input.*` ; (b) quatre constantes de format neuves (13 au lieu de 9) ; (c) quatre codes de refus neufs (`input.unknown_device`, `input.kind_not_injectable`, `input.missing_argument`, `input.text_too_long`) » par « (a) un réglage retiré (`input.text_ring_bytes`) et deux neufs (`input.inject.devices`, `input.background`) : 96 réglages, dont 33 `input.*` ; (b) trois constantes de format neuves (12 au lieu de 9) ; (c) cinq codes de refus neufs (`input.unknown_device`, `input.kind_not_injectable`, `input.missing_argument`, `input.text_too_long`, `input.too_many_platform_producers`) », « ; (f) onze essais neufs ; (g) » par « ; (f) dix-neuf essais neufs ; (g) », et « (h) sources neuves W9 et K1 ; » par « (h) sources neuves W9, K1, R1 et U1 ; ». Dans l'en-tête de l'amendement 8, remplacer « un neuf (`input.inject.devices`) ; quatre codes de refus neufs ; aucun lot neuf » par « deux neufs (`input.inject.devices`, `input.background`) ; cinq codes de refus neufs ; aucun lot neuf ». Dans le bloc du point 16, retirer la ligne qui contient « pub const PLATFORM_PRODUCERS: u8 = 4; ». | en-tête, points 12, 16, 18, 20, 22 |
| 39 | **L'alignement d'une case est celui du socle** (mineur 2). Dans le point 9, remplacer « chaque case est alignée sur l'alignement de cache que le moteur lit au démarrage, jamais sur une taille supposée. **16** » par « chaque case est alignée sur `CACHE_ALIGNMENT_BYTES` de `t3dd_alloc`, fixé à la compilation et vérifié contre la ligne lue au démarrage ; rien ici ne suppose une taille. **16** ». | §3.9, point 9 |
| 40 | **Ce que garantit la correction des cases injectées, et son ordre mémoire** (mineur 3). Dans le point 8, remplacer « au-delà de ce pas. Une injection finie n'est jamais défaite : si elle a fini sans que la frontière ait pris son enregistrement, le second compte le dit, et la correction attend. » par « au-delà de ce pas. Une injection finie avant que la frontière lise les deux comptes n'est jamais défaite : si son enregistrement n'a pas été pris, le second compte le dit, et la correction attend. Une injection qui commence après cette lecture, même finie avant l'écriture de la correction, peut être défaite pendant un pas, jusqu'à ce que la frontière prenne son enregistrement. ». Dans le point 8, remplacer « Les deux opérations sur ce mot se font en acquisition et libération. » par « Ordre mémoire : chaque écriture des deux comptes (`injections_in_flight` + 1 et − 1, `injections_accepted` + 1) est en libération ; la frontière les lit en acquisition, `injections_in_flight` d'abord, puis `injections_accepted`. ». | §3.9, point 8 |
| 41 | **Ce que vérifie `background_presses_dropped_releases_kept`** (mineur 4). Dans le point 26, remplacer « **Essais** : `background_presses_dropped_releases_kept` (`entrees-L1`), » par « **Essais** : `background_presses_dropped_releases_kept` (`entrees-L1`, au jeu de conformité des producteurs : un producteur joué sans le focus, le mot « les appuis sont acceptés » tombé, n'écrit aucun appui, aucun axe, aucun mouvement, et ses relâchés passent ; l'anneau ne filtre rien, c'est le producteur qui filtre, et toute réalisation, celle d'un kit comprise, joue cet essai), ». | §3.20, §12, point 26 |
| 42 | **Le kit d'une console relâche lui-même** (mineur 5). Dans le point 26, remplacer « gilrs (`t3dd-input-pad`) et le producteur d'un kit lisent `ProducerRing::accepts_presses()` : une lecture relâchée par événement, d'un mot qui ne s'écrit qu'aux changements de focus. » par « gilrs (`t3dd-input-pad`) et le producteur d'un kit lisent `ProducerRing::accepts_presses()` : une lecture relâchée par événement, d'un mot qui ne s'écrit qu'aux changements de focus. Quand ils voient le mot tomber, ils appellent eux-mêmes `focus_lost` sur leur anneau, une fois par perte (un booléen à eux) ; un kit qui sait le focus par sa plateforme l'appelle dès qu'il le sait. ». | §3.20, point 26 |
| 43 | **La prise d'effet de `input.background`** (mineur 6). Dans le point 35, remplacer « prise d'effet : au changement de focus suivant (le mot est recalculé au point de service, et les anneaux qui gardent leur booléen le relisent à la perte du focus) » par « prise d'effet : `next_boundary` (« immédiat », `reglages.md` §3.10) : le module recalcule le mot « les appuis sont acceptés » au nœud S3 qui reçoit la valeur ; gilrs et un kit, qui lisent le mot, la suivent tout de suite ; les anneaux du fil principal et des entrées brutes, qui gardent le booléen rendu par `focus_lost`, la suivent au changement de focus suivant, parce qu'ils ne lisent le mot qu'aux changements de focus (aucune lecture par événement) ». | §9, point 35 |
| 44 | **Le focus du processus n'a qu'un écrivain : le fil principal, d'après sa table des fenêtres** (M1 ; **remplace** le point 37 et ce que les points 26 et 42 disent de qui pose le mot). Le mot « les appuis sont acceptés » d'`InputShared` est un mot atomique à deux bits. Le bit **focus** est écrit seulement par `ProducerRing::set_process_focus(focused) -> bool`, qui n'a d'effet que sur l'anneau du producteur `Window`, sur le fil principal ; sur un autre anneau, il ne fait rien. Le bit **keep** est écrit par le module au nœud S3, d'après `input.background`. Chaque bit est écrit par un « ou » ou un « et » atomique sur lui seul. `accepts_presses()` reste une seule lecture relâchée : vrai si l'un des deux bits est posé. **Le fait** : `focused` vaut « au moins une fenêtre de la table du module `window` a le focus ». Cette table garde le focus de chaque fenêtre, si bien que l'ordre dans lequel winit annonce un gain et une perte n'y change rien. À chaque avis de focus d'une fenêtre, le fil principal met sa table à jour, appelle `set_process_focus(table.any_focused())` et garde le booléen rendu ; puis, si la fenêtre a perdu le focus, il appelle `focus_lost` (point 1). **`focus_lost` n'écrit plus jamais le mot** : il relâche les boutons de son anneau, remet ses axes au repos et annule ses doigts (sous `input.focus_loss.release`), puis rend le mot lu dans `Released::accepts_presses`. **Un producteur sur son propre fil** (le fil des entrées brutes, gilrs, un kit) n'écrit jamais le mot. Il appelle `focus_lost` sur son anneau quand il voit le mot passer de vrai à faux, et seulement si le mot est encore faux à ce moment : le fil des entrées brutes le relit en traitant le message du fil principal ; gilrs et un kit le lisent déjà à chaque événement. Un alt-tab rapide ne laisse donc jamais un producteur muet. Un relâché tardif n'arrive presque jamais après le retour du focus. Une course rare reste : le fil des entrées brutes lit le mot encore faux, puis le fil principal le repose à vrai avant que `focus_lost` s'exécute ; son seul effet est qu'une touche réellement tenue est vue relâchée, et qu'il faut l'appuyer de nouveau. **Au départ**, le bit du focus est posé : un hôte sans fenêtre (un outil avec des manettes) accepte les appuis. Une fenêtre entre dans la table sans focus, et ne compte qu'à son premier avis de focus ; le bit ne change qu'à un avis de focus. **Coût** : par entrée, la même lecture qu'aujourd'hui, et rien pour le fil principal ni pour les entrées brutes. Par changement de focus : un parcours de la table des fenêtres (au plus `window.max` cases) et une opération atomique sur le fil principal, plus une lecture sur le fil des entrées brutes. Remplacements, en place : (a) dans le point 26, remplacer « Le fil principal le sait par l'avis de focus de winit. À la perte, il appelle `focus_lost` sur l'anneau `Window` ; au retour, `ProducerRing::focus_gained(window)`. Ces deux appels posent le mot atomique « les appuis sont acceptés » d'`InputShared` (le focus, ou `keep`), une écriture par changement de focus, et `focus_lost` le rend dans `Released::accepts_presses`. » par « Le fil principal le sait par l'avis de focus de winit, et lui seul écrit le bit du focus du mot « les appuis sont acceptés », par `ProducerRing::set_process_focus`, d'après sa table des fenêtres (point 44) ; à la perte du focus d'une fenêtre, il appelle ensuite `focus_lost` sur l'anneau `Window`, qui rend le mot dans `Released::accepts_presses`. » ; (b) dans le point 26, remplacer « il appelle alors `focus_lost` sur son anneau et ne lit plus XInput. » par « s'il lit alors le mot encore faux, il appelle `focus_lost` sur son anneau et ne lit plus XInput. » ; (c) dans le point 26, remplacer « l'appelle dès qu'il le sait. gilrs ne pouvant » par « l'appelle dès qu'il le sait ; aucun d'eux n'écrit le mot (point 44). gilrs ne pouvant » ; (d) dans le point 26, remplacer « **Lots** : le mot, `focus_gained`, `accepts_presses` et `focus_lost` étendu (axes, doigts) vont à `entrees-L1`, premier temps ; l'appel de `focus_gained` et le booléen du fil principal à `fenetre-L1` » par « **Lots** : le mot à deux bits, `set_process_focus`, `accepts_presses` et `focus_lost` étendu (axes, doigts) vont à `entrees-L1`, premier temps ; l'appel de `set_process_focus` d'après la table des fenêtres, et le booléen du fil principal, à `fenetre-L1` » ; (e) dans le point 37, remplacer « **`focus_lost` pose toujours le mot « les appuis sont acceptés »** » par « (**remplacé par le point 44** : `focus_lost` n'écrit plus le mot) **`focus_lost` pose toujours le mot « les appuis sont acceptés »** » ; (f) dans le point 36, `focus_gained` au retour du focus devient `set_process_focus` d'après la table des fenêtres à chaque avis de focus (point 44). | §3.9, §4, points 26, 36, 37, 42 |
| 45 | **Une fin de doigt n'est jamais perdue** (M2 ; **précise** le point 6 tel que le point 25 l'a écrit). Quand un `End` ou un `Cancel` ne tient pas dans l'anneau (qu'il soit réel, ou synthétique, venu de `focus_lost` ou de `detach`), l'anneau pose le bit de sa place dans un mot de bits **« fin due »**. Ce mot est partagé avec la frontière : `input.touch.max_points` bits atomiques par anneau, plus un mot atomique par place qui tient l'appareil du doigt, tous réservés à l'ouverture de l'anneau. Seulement quand une fin ne tient pas, le producteur écrit l'appareil de la place, pose son bit (libération), puis compte le débordement. Il ne donne cette place à aucun nouveau doigt tant que le bit reste posé ; il le relit, mais seulement pour une place qu'il sait due. Une fin perdue a compté un débordement : la frontière suivante resynchronise donc ce producteur (§3.9), et lit alors son mot « fin due » (acquisition). Pour chaque bit posé, elle remet un `Cancel` marqué `SYNTHETIC` et `OVERFLOW` (l'appareil de la place, la place pour code, `NO_WINDOW`, l'heure de la frontière), après les enregistrements qu'elle a déjà remis à ce pas. Elle le jette si l'appareil n'est plus dans sa case, puisque son `Detach` a déjà fini ses doigts. Puis elle efface le bit (« et » atomique, libération), ce qui rend la place au producteur. **Borne** : le lecteur reçoit la fin d'un doigt au plus tard à la frontière qui suit le débordement, même si l'anneau ne reçoit plus rien. **Coût** : rien par entrée ; rien par pas sans débordement, car la frontière ne lit ce mot que pour un producteur qui a débordé ; sur un débordement, un mot et un bit écrits par fin perdue, puis, à la frontière, un parcours de ⌈`input.touch.max_points` ÷ 64⌉ mots par producteur débordé. Dans le point 6, remplacer « locales à l'anneau. Le code de l'enregistrement est la place » par « locales à l'anneau. Une fin de doigt qui ne tient pas dans l'anneau est récrite, en `Cancel` synthétique, avant l'écriture suivante (point 45). Le code de l'enregistrement est la place ». Essai : `finger_end_never_lost_on_full_ring`. Lot : `entrees-L1`, premier temps. | §3.9, §6, point 6 |
| 46 | **Un retrait confirmé sans son enregistrement est remis quand même** (F1 et N1 ; **précise** le point 14). `detach` marque d'abord la case retirée, puis pousse son enregistrement de retrait ; il ne pose la marque « retrait perdu » qu'en cas d'échec, avant de compter le débordement : un retrait n'est jamais confirmé en avance quand son enregistrement est dans l'anneau. Quand la resynchronisation confirme un retrait dont l'enregistrement a été perdu, la frontière remet un `Detach` synthétique (`SYNTHETIC` et `OVERFLOW`, l'heure de la frontière). Le lecteur voit donc toujours le départ d'un appareil, et tient pour finis ses boutons, ses axes et ses doigts ; le module sait aussi quel appareil part, pour `input.device.removed`. Un producteur n'écrit que pour un appareil « branché » (F2) : `DeviceTable` lui donne une vérification à part, sur l'identifiant entier (état « branché » et génération entière : une lecture du mot de la case, comme aujourd'hui), ce qui lève aussi le cas d'un identifiant gardé 65 536 générations. `holds_compact` ne change pas : la frontière s'en sert, et doit accepter une case « retirée » (les relâchés et le retrait encore dans l'anneau). Coût : seulement quand un retrait a été perdu. | §3.9, point 14 |
| 47 | **Après un débordement, des événements en attente peuvent sortir jusqu'à un pas en avance : c'est admis** (F3). Au §3.9, « Anneau plein », remplacer « court que l'intervalle de débordement. » par « court que l'intervalle de débordement. La resynchronisation suit le tableau, qui voit déjà les écritures encore dans l'anneau : un appui ou un relâché daté après l'instant de la frontière en sort donc jusqu'à un pas en avance, à l'heure de la frontière, sans sa fenêtre, et son vrai enregistrement est ensuite jeté comme ne changeant rien. Rien n'est perdu ni joué deux fois ; seules l'heure et la fenêtre de ces quelques événements sont perdues, et seulement après un débordement, qui est déjà compté. Attendre que l'anneau soit vidé avant de resynchroniser garderait l'heure, mais laisserait une touche tenue tant que l'anneau n'est pas vidé. ». | §3.9 |
| 48 | **Une répétition de touche ne passe que si la touche est tenue** (F4). La frontière jette un enregistrement `REPEAT` dont la touche est relâchée d'après ce qu'elle tient, et le compte comme les fronts qui ne changent rien (`DrainReport::dropped`). Coût : le test d'un bit qu'elle tient déjà, seulement pour un enregistrement `REPEAT`. | §3.10 |
| 49 | **Le compte des doigts dit juste** (F6 ; **précise** le point 6). `touch_points_full` ne compte qu'un début de toucher refusé faute de place. Un déplacement ou une fin d'un doigt que l'anneau ne connaît pas (sa place a été rendue par une annulation, ou son début refusé) est jeté et compté à part : `Written::UnknownFinger`, et le compte neuf `touch_unknown_finger` par producteur, lu par `input.status`. Dans le point 6, remplacer « Un doigt de plus que les places est refusé et compté (`Written::TouchPointsFull`, `touch_points_full` par producteur, lu par `input.status`). » par « Un début de toucher de plus que les places est refusé et compté (`Written::TouchPointsFull`, `touch_points_full` par producteur, lu par `input.status`) ; la suite d'un doigt inconnu est jetée et comptée à part (`Written::UnknownFinger`, `touch_unknown_finger`, point 49). ». Coût : aucun de plus. | §3.9, §9 (`input.status`), point 6 |
| 50 | **Le contrat d'un producteur sur son fil, et le jeu de conformité qui le vérifie** (F8 ; **précise** les points 13 et 42). La documentation d'`InputProducer` dit : un producteur lit `ProducerRing::accepts_presses()`. Quand il le voit passer à faux, il appelle lui-même `focus_lost(NO_WINDOW, …)` sur son anneau, une fois par perte : il ne sait pas quelle fenêtre a perdu le focus. Tant que le mot reste faux, il n'écrit ni appui, ni axe, ni mouvement, ni toucher, ni texte, mais ses relâchés passent. Il n'écrit jamais le mot. Le jeu de conformité le vérifie, comme le dit le point 55 : il fait tomber le bit du focus par `set_process_focus(false)` sur l'anneau `Window`, puis compte les relâchés du producteur et les appuis qu'il n'écrit pas. Essai `producer_releases_when_focus_falls`, joué par toute réalisation, celle d'un kit comprise. | §3.20, points 13, 42 |
| 51 | **Le bloc du point 16.** (a) Remplacer « always stores whether presses are accepted; releases, rests the axes and cancels the fingers unless input.focus_loss.release is false » par « never writes the focus word, returns it; releases, rests the axes and cancels the fingers of this ring unless input.focus_loss.release is false ». (b) Dans le bloc de code (le point 34 cite aussi cette ligne et ne change pas), la ligne de `focus_gained` devient `pub fn set_process_focus(&mut self, focused: bool) -> bool;`, pour l'anneau de `Window` seulement, sur le fil principal : le seul écrivain du bit du focus ; elle rend si les appuis sont acceptés. (c) Remplacer « pub enum Written { Pushed, Overflowed, StaleDevice, UnknownCode, TouchPointsFull } » par « pub enum Written { Pushed, Overflowed, StaleDevice, UnknownCode, TouchPointsFull, UnknownFinger } ». | §4, point 16 |
| 52 | **§12, les essais.** S'ajoutent, au lot `entrees-L1` : `focus_bit_follows_the_windows_not_the_last_caller` (un `focus_lost` tardif d'un autre anneau, après le retour du focus, laisse les appuis acceptés), `finger_end_never_lost_on_full_ring`, `producer_releases_when_focus_falls` (au jeu de conformité) ; `focus_loss_releases_every_held_button` couvre aussi un anneau plein (`Released::overflowed` non nul, puis le relâché récrit par la frontière suivante). Au lot `fenetre-L1` : `focus_order_between_two_windows_keeps_presses` (un gain annoncé avant la perte de l'autre fenêtre). Le compte du point 22 (f) est tenu par le point 58. | §12, point 22 |
| 53 | **Les lots du §14.** `entrees-L1`, critère de fin : ajouter `lost_detach_is_given_back`, `repeat_of_released_key_is_dropped`, `unknown_finger_counted_apart`, `focus_bit_follows_the_windows_not_the_last_caller`, `finger_end_never_lost_on_full_ring`, `producer_releases_when_focus_falls`. `fenetre-L1`, contenu : ajouter « ; le bit du focus du processus posé par `set_process_focus` d'après la table des fenêtres, avant `focus_lost` (point 44) » ; critère : ajouter `focus_order_between_two_windows_keeps_presses`. `entrees-L3` et `entrees-L4`, contenu : ajouter « ; `focus_lost` appelé par le producteur sur son fil, sans jamais écrire le mot (points 44, 50) ». | §14 |
| 54 | **La fin d'un doigt perdue est remise par la frontière, au plus tard à la frontière qui suit le débordement** (majeur ; **remplace** le mécanisme du point 45 ; le titre du point 45 reste vrai). Dans le point 45, remplacer « Ce mot est local à l'anneau : `input.touch.max_points` bits, réservés à l'ouverture. La place garde son appareil, et n'est donnée à aucun nouveau doigt tant que son bit est posé. Avant chaque écriture suivante, si ce mot n'est pas nul, l'anneau écrit d'abord un `Cancel` marqué `SYNTHETIC` et `OVERFLOW` (fenêtre `NO_WINDOW`, point 23) pour chaque place due, puis efface son bit et rend la place quand le `Cancel` tient. Le lecteur reçoit donc toujours la fin d'un doigt, et avant tout ce qui suit dans l'anneau. **Coût** : rien d'atomique ; par écriture, le test d'un mot local, nul quand rien n'est dû ; anneau plein, un bit posé par fin perdue, puis un `Cancel` par place due à la première écriture qui tient. » par « Ce mot est partagé avec la frontière : `input.touch.max_points` bits atomiques par anneau, plus un mot atomique par place qui tient l'appareil du doigt, tous réservés à l'ouverture de l'anneau. Seulement quand une fin ne tient pas, le producteur écrit l'appareil de la place, pose son bit (libération), puis compte le débordement. Il ne donne cette place à aucun nouveau doigt tant que le bit reste posé ; il le relit, mais seulement pour une place qu'il sait due. Une fin perdue a compté un débordement : la frontière suivante resynchronise donc ce producteur (§3.9), et lit alors son mot « fin due » (acquisition). Pour chaque bit posé, elle remet un `Cancel` marqué `SYNTHETIC` et `OVERFLOW` (l'appareil de la place, la place pour code, `NO_WINDOW`, l'heure de la frontière), après les enregistrements qu'elle a déjà remis à ce pas. Elle le jette si l'appareil n'est plus dans sa case, puisque son `Detach` a déjà fini ses doigts. Puis elle efface le bit (« et » atomique, libération), ce qui rend la place au producteur. **Borne** : le lecteur reçoit la fin d'un doigt au plus tard à la frontière qui suit le débordement, même si l'anneau ne reçoit plus rien. **Coût** : rien par entrée ; rien par pas sans débordement, car la frontière ne lit ce mot que pour un producteur qui a débordé ; sur un débordement, un mot et un bit écrits par fin perdue, puis, à la frontière, un parcours de ⌈`input.touch.max_points` ÷ 64⌉ mots par producteur débordé. ». Dans le point 6, remplacer « locales à l'anneau. Une fin de doigt qui ne tient pas dans l'anneau est récrite, en `Cancel` synthétique, avant l'écriture suivante (point 45). Le code de l'enregistrement est la place : c'est » par « locales à l'anneau. Une fin de doigt qui ne tient pas dans l'anneau est remise par la frontière qui suit, en `Cancel` synthétique (points 45 et point 54). Le code de l'enregistrement est la place : c'est ». Essai `finger_end_never_lost_on_full_ring` : l'anneau est plein, une fin est perdue, puis plus rien n'est écrit ; la frontière suivante remet le `Cancel`, et la place se rouvre. | §3.9, §6, points 6 et 45 |
| 55 | **Le jeu de conformité des producteurs et la perte du focus** (zone C, M1 ; **précise** le point 50). (a) **Faire tomber le focus** : le jeu ouvre aussi l'anneau `Window` de son `InputShared`, celui qui seul écrit le bit du focus (point 44). Il appelle `set_process_focus(false)` sur cet anneau pour faire tomber le focus, puis `set_process_focus(true)` pour le rendre ; il n'appelle jamais `focus_lost` sur l'anneau du producteur essayé. (b) **Ce que compte `producer_releases_when_focus_falls`** : des touches sont tenues quand le focus tombe ; au premier pas pris ensuite, le jeu attend en plus, de ce producteur, un relâché `SYNTHETIC` par bouton tenu sur ses cases, et un axe au repos par axe qui ne l'était pas. Il ne compte pas ces relâchés comme des enregistrements de trop. Après ce pas, aucun bit n'est tenu sur ses cases. Les appuis, axes et mouvements que le jeu joue tant que le focus est tombé sont attendus **non écrits** ; les relâchés joués sont attendus écrits, puis jetés par la frontière comme ne changeant rien. Au retour du focus, un appui joué est écrit de nouveau. Chaque attente est bornée en regards, et finit en échec nommé. (c) **Le producteur de référence** (`StepProducer`) lit `accepts_presses()` à chaque pas ; au passage de vrai à faux, il appelle `focus_lost(NO_WINDOW, …)` sur son anneau ; tant que le mot est faux, il n'écrit ni appui, ni axe, ni mouvement, et ses relâchés passent. Il passe l'essai, et un producteur qui ne relâche rien l'échoue. (d) **Un producteur de fenêtre** n'est pas un `InputProducer`, car il n'a pas de fil à lui : `check_producer` refuse `ProducerKind::Window` et `ProducerKind::GameController` par un échec nommé : tous deux écrivent sur le fil principal (point 26 ; amendement 8 point 86). Le chemin de la fenêtre s'essaie par `window_conformance` (`fenetre-L1`) : à un avis de perte du focus, `set_process_focus` vient avant `focus_lost` ; ses relâchés portent la fenêtre ; aucun appui n'est écrit sans le focus. Dans le point 50, remplacer « Le jeu de conformité le vérifie : il fait tomber le bit du focus, puis attend, borné en regards, que le producteur ait relâché ses boutons et remis ses axes au repos, et qu'il n'écrive plus d'appui. » par « Le jeu de conformité le vérifie, comme le dit le point 55 : il fait tomber le bit du focus par `set_process_focus(false)` sur l'anneau `Window`, puis compte les relâchés du producteur et les appuis qu'il n'écrit pas. ». Lot : `entrees-L1`, premier temps (`conformance.rs`). | §3.20, §12, point 50 |
| 56 | **Le retrait : l'ordre de `detach`, et la vérification du producteur** (**corrige** le point 46). Dans le point 46, remplacer « `detach` pousse d'abord son enregistrement de retrait, et ne pose la marque « retrait perdu » qu'en cas d'échec, avant de compter le débordement » par « `detach` marque d'abord la case retirée, puis pousse son enregistrement de retrait ; il ne pose la marque « retrait perdu » qu'en cas d'échec, avant de compter le débordement ». Dans le point 46, remplacer « Un producteur n'écrit que pour un appareil « branché » : une case « retirée » est refusée comme périmée (F2), et c'est la même lecture du mot de la case qu'aujourd'hui. » par « Un producteur n'écrit que pour un appareil « branché » (F2) : `DeviceTable` lui donne une vérification à part, sur l'identifiant entier (état « branché » et génération entière : une lecture du mot de la case, comme aujourd'hui), ce qui lève aussi le cas d'un identifiant gardé 65 536 générations. `holds_compact` ne change pas : la frontière s'en sert, et doit accepter une case « retirée » (les relâchés et le retrait encore dans l'anneau). ». Essai `lost_detach_is_given_back`. | §3.9, point 46 |
| 57 | **La valeur de départ du focus, et une course qui reste** (mineurs ; **précise** le point 44). Dans le point 44, remplacer « Un alt-tab rapide ne laisse donc jamais un producteur muet, et un relâché tardif n'arrive plus après le retour du focus. » par « Un alt-tab rapide ne laisse donc jamais un producteur muet. Un relâché tardif n'arrive presque jamais après le retour du focus. Une course rare reste : le fil des entrées brutes lit le mot encore faux, puis le fil principal le repose à vrai avant que `focus_lost` s'exécute ; son seul effet est qu'une touche réellement tenue est vue relâchée, et qu'il faut l'appuyer de nouveau. **Au départ**, le bit du focus est posé : un hôte sans fenêtre (un outil avec des manettes) accepte les appuis. Une fenêtre entre dans la table sans focus, et ne compte qu'à son premier avis de focus ; le bit ne change qu'à un avis de focus. ». | §3.9, point 44 |
| 58 | **Le point 34 et le point 22, accordés** (mineurs). Dans le point 34, remplacer « (c) Après la ligne qui contient » par « (c) (**remplacé par le point 51 (b)** : `set_process_focus`) Après la ligne qui contient ». Dans le point 22, remplacer « ; (f) onze essais neufs ; (g) une demande neuve » par « ; (f) vingt-deux essais neufs ; (g) une demande neuve ». Dans le point 52, remplacer « Dans le point 22, remplacer « ; (f) quinze essais neufs ; (g) » par « ; (f) dix-neuf essais neufs ; (g) ». » par « Le compte du point 22 (f) est tenu par le point 58. ». Le compte : 11 essais (points 1 à 22), 4 (points 23 à 36), 4 (points 44 à 53) et 3 (point 59), soit 22. | points 22, 34, 52 |
| 59 | **Un essai nommé pour les points 46, 48 et 49** (mineur). Au lot `entrees-L1` : `lost_detach_is_given_back` (point 46 : le retrait perdu sur un anneau plein ; la frontière remet un `Detach` synthétique, et la case se libère) ; `repeat_of_released_key_is_dropped` (point 48 : une répétition d'une touche que la frontière tient pour relâchée est jetée et comptée) ; `unknown_finger_counted_apart` (point 49 : le déplacement et la fin d'un doigt inconnu sont comptés `touch_unknown_finger`, et `touch_points_full` ne compte que les débuts refusés). Dans le point 53, remplacer « `entrees-L1`, critère de fin : ajouter `focus_bit_follows_the_windows_not_the_last_caller` » par « `entrees-L1`, critère de fin : ajouter `lost_detach_is_given_back`, `repeat_of_released_key_is_dropped`, `unknown_finger_counted_apart`, `focus_bit_follows_the_windows_not_the_last_caller` ». | §12, §14, point 53 |
| 60 | (relecture de conformité des points 54 à 59, deux mineurs ; **précise** les points 54 et 55) (a) **Un déplacement venu d'un doigt fini est jeté par le lecteur.** Les déplacements d'un doigt datés après l'instant de la frontière restent dans l'anneau et sortent au pas suivant, après le `Cancel` que la frontière a remis : un déplacement d'une place que le lecteur tient pour finie, venu de l'ancien doigt, est jeté par le lecteur ; il sort toujours avant le début d'un nouveau doigt sur cette place, puisque l'anneau garde son ordre. C'est le cas que le point 47 admet déjà. Coût : une comparaison pour un déplacement, déjà faite. (b) **Ce que `window_conformance` vérifie à la perte du focus** est au lot `fenetre-L1` : `set_process_focus` avant `focus_lost` ; des relâchés qui portent la fenêtre ; aucun appui sans le focus (point 55) | §3.9, §12, §14 |
| 61 | **Ce que compte la frontière : un enregistrement de la file remis ou jeté, pas seulement tiré** (texte 4 de l'auteur, complété par la conformité courte du module ; ses mineurs 7 et 12 ; **précise** le point 8). Dans le point 8, remplacer « et que le second égale le nombre d'enregistrements qu'elle a pris de la file depuis l'allumage (un compte à elle), elle compare les cases injectées » par « et que le second égale le nombre d'enregistrements de la file qu'elle a remis ou jetés depuis l'allumage (un compte à elle), elle compare les cases injectées » ; remplacer « Sinon, elle reporte la correction au pas suivant (un booléen à elle). » par « Sinon, elle reporte la correction au pas suivant (un booléen à elle). Une tête tirée de la file mais datée après l'instant de la frontière (un rejeu par `at_ns`) n'est pas comptée : la correction attend sa remise, et chaque pas de cette attente paie les deux lectures en acquisition. La compter à sa sortie de la file ferait défaire par la correction une injection finie, dont la case est écrite et l'enregistrement pas encore remis. Une injection datée en avance écrit sa case dès qu'elle passe la file : le tableau la montre avant que la frontière remette son enregistrement. » ; remplacer « rejoignent l'ordre de la file au plus un pas après la dernière injection » par « rejoignent l'ordre de la file au plus un pas après la remise de la dernière injection » ; remplacer « Essai `concurrent_injections_agree_within_one_step` : deux fils, la même touche, les ordres de la course écrits un à un ; et essai `finished_injection_is_never_undone` : un seul fil, dont l'injection finit entre la prise de la file et la lecture des comptes. » par « Essai `concurrent_injections_agree_within_one_step` : deux fils, la même touche, les ordres de la course écrits un à un ; et essai `finished_injection_is_never_undone` : un seul fil, dont l'injection finit entre la prise de la file et la lecture des comptes ; il éprouve aussi une tête tirée de la file et datée après l'instant de la frontière, que la correction attend (la faute posée : compter l'enregistrement à sa sortie de la file). ». Rien ne change quand rien n'est injecté. Lot : `entrees-L1`, second temps. | §3.9, §12, amendement 8 point 8 |
| 62 | **Un appel trop long : `command.limit_exceeded`** (texte 5 ; l'ordre des vérifications suit le mineur 3, qui compte d'abord les événements de l'appel ; **précise** le §9 et le point 18 (f)). Dans la ligne `input.event.simulate` du §9, remplacer « identifiants d'injection, nombre accepté ; » par « identifiants d'injection, nombre accepté ; l'appel se vérifie dans cet ordre, et rien n'est injecté s'il est refusé : plus de `input.inject.max_events` événements dans l'appel, refus `command.limit_exceeded`, le code général du registre ; puis un seul texte qui demande plus de morceaux que cette borne, refus `input.text_too_long` ; puis plus de morceaux que la borne au total, un texte comptant un événement par morceau, refus `command.limit_exceeded` ; ». Dans le point 18 (f), remplacer « `input.ring_full`, `input.unknown_code`, `input.unknown_device` » par « `command.limit_exceeded`, `input.unknown_code`, `input.unknown_device` » (`input.ring_full` passe aux avertissements, point 63). Coût : une comparaison par appel avant toute réserve, sur le fil de la commande, hors de l'image. Lot : `entrees-L1`, second temps. | §9 (`input.event.simulate`), amendement 8 point 18 (f) |
| 63 | **La file pleine : un avertissement, et ce qui est passé** (texte 6 ; **précise** le §9 et les points 11 et 18 (f)). Dans la ligne `input.event.simulate` du §9, remplacer « refus nommé (`input.ring_full`, `input.unknown_code`) » par « refus nommé (`input.unknown_code`) ; à la file pleine, l'événement qui ne tient pas et ceux qui le suivent dans l'appel ne sont pas injectés : la réponse dit ceux qui sont passés (`accepted`, `injections`) et porte l'avertissement `input.ring_full` ; si rien n'est passé, la réponse est `unchanged`, avec le même avertissement ». Dans le point 11, remplacer « La file pleine refuse les morceaux qui ne tiennent pas, et la réponse dit combien sont passés, comme pour tout appel ; ceux qui sont passés sont des frappes complètes, jamais un texte qui attend sa fin. Deux écrivains » par « À la file pleine, le morceau qui ne tient pas et les événements qui le suivent dans l'appel ne sont pas injectés : la réponse dit ceux qui sont passés (`accepted`, `injections`) et porte l'avertissement `input.ring_full`, ou bien elle est `unchanged`, avec le même avertissement, si rien n'est passé ; ceux qui sont passés sont des frappes complètes, jamais un texte qui attend sa fin. Deux écrivains ». Dans le point 18 (f), remplacer « (g) `input.status`, dans ce qu'il rend » par « Avertissement : `input.ring_full` (point 63). (g) `input.status`, dans ce qu'il rend ». Coût : aucun de plus. Lot : `entrees-L1`, second temps. | §9 (`input.event.simulate`), amendement 8 points 11 et 18 (f) |
| 64 | **Ce que le §9 promet aux commandes d'`entrees-L1` et qu'un autre lot apporte** (texte 7, tel que la conformité le complète ; **précise** le §9 et le §14). Ce que `input.status`, `input.device.list` et `input.state.get` lisent d'un autre lot vient avec ce lot ; jusque-là, ces champs et cet argument sont absents de la réponse et du schéma, pas vides. Le chemin pris de l'heure se lit dès `entrees-L1`, par producteur, dans sa source d'heure. Dans les lignes de lot du §14 de l'amendement 8, `entrees-L1`, remplacer « commandes `input.status`, `input.device.list`, `input.device.get`, `input.state.get`, `input.event.simulate` ; amendement 8 points 1 à 15. » par « les cinq commandes `input.status`, `input.device.list`, `input.device.get`, `input.state.get`, `input.event.simulate`, sans ce qu'elles lisent d'autres lots (point 64) ; amendement 8 points 1 à 15. ». Au §14, ligne `entrees-L2`, remplacer « `input.element.wait`, `input.age.get` » par « `input.element.wait`, `input.age.get` ; dans les commandes d'`entrees-L1`, l'argument `player?` d'`input.state.get`, le joueur et la source liés d'`input.device.list`, l'échantillonneur et la carte d'`input.status` (point 64) » ; ligne `entrees-L3`, remplacer « la lecture de ce qui arrête les fils de gilrs et leur compte » par « la lecture de ce qui arrête les fils de gilrs et leur compte ; dans `input.status`, le chemin pris des manettes (gilrs) (point 64) » ; ligne `entrees-L4`, remplacer « GameController d'Apple (par la frontière) ; choix des chemins » par « GameController d'Apple (par la frontière) ; choix des chemins ; dans `input.status`, les chemins pris de la souris et des manettes (entrées brutes, XInput, GameController) (point 64) ». Coût : aucun ; aucun champ vide n'est écrit. Essai : chaque lot nommé ajoute les siens. | §9 (`input.status`, `input.device.list`, `input.state.get`), §14, amendement 8 lignes de lot |
| 65 | **Les événements du module viennent dans un troisième temps d'`entrees-L1`, après `modules-garde`** (texte 7 bis, majeur M1 de la conformité courte du module ; **corrige** l'amendement 7 point 2, tel que le point 33 l'a écrit). Un module en marche n'émet que par la poignée de `core.md` amendement 25 point 195, que code `modules-garde`. Dans l'amendement 7, point 2, remplacer « Lot : `entrees-L1`, second temps, avec le module et son `serve` (§14). **Point 3** : (mineur 9 » par « Lot : un troisième temps d'`entrees-L1`, après `modules-garde` (`core.md` amendement 25 point 195, `TopicEmitter`) : les sujets `input.ring_overflowed`, `input.device.added` et `input.device.removed` déclarés dans le jeu de commandes du module ; leurs émetteurs faits à la préparation ; la minuterie du module à `input.report_interval_ms` ; `serve` qui dit, au plus une fois par intervalle et par producteur, les débordements depuis le dernier dit ; `input.device.added` et `input.device.removed` émis par la frontière quand elle remet le branchement ou le retrait d'un appareil (amendement 8 point 46), une lecture atomique quand personne n'écoute ; un essai pour chacun. D'ici là, le compte `overflowed` de chaque producteur se lit par `input.status`, et `input.report_interval_ms` n'a pas de lecteur (§14). **Point 3** : (mineur 9 ». Dans les lignes de lot du §14 de l'amendement 8, `entrees-L1`, critère de fin, remplacer « `platform_producer_plugs_in_without_engine_change` ; `tools/check.sh`. » par « `platform_producer_plugs_in_without_engine_change` ; au troisième temps, après `modules-garde` (point 65) : `ring_overflow_reported_once_per_interval`, `device_events_follow_attach_and_detach` ; `tools/check.sh`. ». Coût : aucun par événement écrit ; à la frontière, par branchement ou retrait remis, une lecture atomique quand personne n'écoute, sinon un enregistrement fixe dans une file sans verrou (`core.md` amendement 25 point 195) ; à `serve`, une lecture relâchée des débordements par producteur ouvert, au plus une fois par intervalle. | amendement 7 point 2 ; §14 ; `P2-lots.md` |
| 66 | **`dry_run?` n'est pas un argument des commandes `input.*`** (texte 8, étendu par la conformité ; **corrige** le §9 et le point 18 (f)). La marche à blanc est l'option `dry_run` de l'enveloppe d'appel, que toute commande accepte, servie par la fonction `#[plan]` de la commande ; celle d'`input.event.simulate` vérifie chaque événement et n'écrit rien ; celles des commandes d'`entrees-L2` viennent avec ce lot. Au §9, remplacer « `at_ns?` ; `dry_run?` » par « `at_ns?` » (`input.event.simulate`) ; « `input.map.reload` \| `dry_run?` » par « `input.map.reload` \| — » ; « `off?` (noms), `dry_run?` » par « `off?` (noms) » (`input.situation.set`) ; « `gesture?`, `dry_run?` » par « `gesture?` » (`input.row.set`) ; « `slot?`, `situations?`, `dry_run?` » par « `slot?`, `situations?` » (`input.row.remove`) ; « `player`, `dry_run?` » par « `player` » (`input.row.clear`) ; « `smoothing_ms`, `dry_run?` » par « `smoothing_ms` » (`input.shape.set`). Dans le point 18 (f), remplacer « `pressure?`, `text?` ; `dry_run?` » par « `pressure?`, `text?` ». Coût : aucun. Lot : `entrees-L1`, second temps, pour `input.event.simulate` (son plan est déjà écrit) ; les autres avec leurs lots. | §9, amendement 8 point 18 (f) |
| 67 | **La façade ne démarre les modules qu'après la déclaration de la ressource d'`input`** (majeur M2 de la conformité courte du module ; **précise** le §14). `input` reste pris par défaut dans tout jeu neuf, allumé en développement comme livré : son manifeste ne change pas. Le lot `core-L7b` (la façade qui démarre les modules) ne fusionne dans `develop` qu'après la déclaration de l'état du module, `declared.resources(&INPUT_RESOURCES)` dans `declare` (`core.md` amendement 25 point 194), qu'`entrees-L1` écrit dans les retouches de son second temps, contre `lot/P1-core-L6`, qui porte déjà `ModuleDeclarations::resources` ; `entrees-L1` ne fusionne pas sans elle et fusionne après `core-L6`, si bien que `develop` n'a jamais `input` sans sa ressource déclarée ; l'ordre qui suit reste une seconde garde. Sans cet ordre, l'installation d'`input` se heurterait à un type de ressource inconnu du monde, l'hôte arrêterait les modules déjà installés, et tout jeu neuf refuserait de démarrer. **Écarté** : retirer `input` des modules pris par défaut jusque-là, parce qu'un jeu créé dans l'intervalle garderait un manifeste sans `input`, à reprendre à la main, et que le manifeste du module changerait deux fois. Au §14, ligne `entrees-L1`, remplacer « la porte de P1 et ce que la table ci-dessus nomme » par « la porte de P1 et ce que la table ci-dessus nomme ; pour déclarer sa ressource, le second temps de `core-L6` (`core.md` amendement 25 point 194) ; pour son troisième temps, `modules-garde` (point 65) ; et `core-L7b` ne fusionne dans `develop` qu'après la déclaration de sa ressource (point 67) ». Essai : `the_module_declares_its_settings_codes_and_offer` voit aussi le jeu de ressources d'`input` parvenir à l'hôte. Coût : aucun ; un jeu de types déclaré au lancement. | §14 ; `P2-lots.md` (`entrees-L1`, `core-L7b`) |
| 68 | **Les fichiers et les emplois d'`entrees-L1`** (mineur 9 ; **précise** le §14). Dans les lignes de lot du §14 de l'amendement 8, `entrees-L1`, remplacer « - *Fichiers possédés* : inchangés. » par « - *Fichiers possédés* : ceux du §14, plus `crates/t3dd_input/src/{test_support,module/tests,inject/tests,producer/tests}.rs`, `docs/manual/input.md` et sa ligne de `docs/manual/README.md` (point 68). ». Au §14, dans la table de ce que les lots emploient de P1, remplacer « `t3dd_collections` (`SpscRing`, `BoundedQueue`) ; » par « `t3dd_collections` (`SpscRing`, `BoundedQueue`) ; `t3dd_ecs` (la ressource d'état du module, dans le monde de la piste principale) ; ». Coût : aucun. | §14, amendement 8 lignes de lot |
| 69 | **La borne des producteurs d'un kit, bien dite** (mineur 11 ; **corrige** le point 29). Dans le point 29, n est le nombre de fabricants : c'est le numéro 5 + n qui était mal dit, pas la borne de 251. Remplacer « le numéro 5 + n tient dans l'octet du producteur d'une description, donc n vaut au plus 251 » par « les producteurs du kit portent les numéros 5 à 4 + n, et le dernier tient dans l'octet du producteur d'une description : n vaut au plus 251 (numéros 5 à 255), et l'indice d'un producteur du kit, de 0 à n − 1, au plus 250 ». Le code le tient déjà (`PLATFORM_PRODUCERS_MOST` = 251, numéros 5 à 255) ; coût : aucun ; essai : `the_producers_of_a_kit_run_on_their_threads_and_stop_with_the_module` (le refus des 252). | §3.20, amendement 8 point 29 |
| 70 | **`input.text_too_long` a deux causes** (mineur 13 ; **précise** le point 11). Dans le message du point 11, remplacer « coupez-le en plusieurs appels » par « coupez-le en plusieurs appels ; ou bien un morceau poussé seul par `InjectionPort::push` dépasse `TEXT_PIECE_BYTES` octets ». Coût : aucun. Lot : `entrees-L1`, second temps (le message et la doc du code). Essai : `the_commands_inject_touches_and_texts_and_name_their_refusals` lit le message. | §3.10, amendement 8 point 11 |
| 71 | **`dry_run?` n'est pas non plus un argument des commandes `window.*` et `xr.*`** (proposition de l'architecte : la raison du point 66 vaut pour elles, sans quoi le §9 se contredit d'une ligne à l'autre ; **corrige** le §9). Au §9, remplacer « `ime?`, `dry_run?` » par « `ime?` » (`window.create`) ; « `attention`, `dry_run?` » par « `attention` » (`window.set`) ; « `id`, `dry_run?` » par « `id` » (`window.destroy`) ; « `xr.session.create` \| `dry_run?` » par « `xr.session.create` \| — » ; « `xr.session.destroy` \| `dry_run?` » par « `xr.session.destroy` \| — ». La marche à blanc de ces commandes est celle de l'enveloppe, servie par leur `#[plan]`, dans leurs lots (`fenetre-L1` ; `xr-L1`, et `xr-L2` pour le refus sous visionOS). Leur plan répond de ce que le moteur sait déjà, sans appeler le système, le runtime ni la carte (`commandes.md` §3.6 : un essai à blanc ne simule rien) ; celui de `xr.session.create` dit l'état du module, son blocage et la liste du verrou de la carte, et ne charge pas le runtime. Aucune de ces commandes n'a besoin d'un essai à blanc à elle. | §9 |
| 72 | (conformité des points 61 à 71 : conforme après retouches, quatre majeurs et huit mineurs ; précisions, versées en place) (a) **Précise le point 62 : l'ordre des refus de `input.event.simulate`.** D'abord le nombre d'événements de l'appel (`command.limit_exceeded`, avant toute réserve) ; puis chaque événement, dans l'ordre de l'appel : ses refus nommés (`input.unknown_code`, `input.unknown_device`, `input.kind_not_injectable`, `input.missing_argument`, `input.time_out_of_range`, `input.value_out_of_range`) et, pour un texte qui demande à lui seul plus de morceaux que la borne, `input.text_too_long` ; dès que le total des morceaux dépasse la borne, `command.limit_exceeded` ; **le premier refus rencontré est rendu**. Une seule passe. Essai : `the_commands_inject_touches_and_texts_and_name_their_refusals` joue un appel à deux fautes. (b) **Précise le point 67 : la ressource d'`input` se déclare dans les retouches du second temps**, contre `lot/P1-core-L6`, qui porte déjà `ModuleDeclarations::resources` ; `entrees-L1` ne fusionne pas sans elle et fusionne après `core-L6`, si bien que `develop` n'a jamais `input` sans sa ressource déclarée ; l'ordre imposé à `core-L7b` reste une seconde garde. (c) **Points 66 et 71** : `dry_run?` est retiré des dix lignes du §9 qui le gardaient encore (deux de `window.*`, six de `input.*`, les deux `xr.session.*`) ; le plan de `xr.session.create` répond avec ce que le moteur sait déjà, sans charger le runtime. (d) **Précise le point 65 : la minuterie du module ne tourne pas au repos.** La frontière, quand elle voit un débordement, demande le service du module ; `serve` dit le débordement et arme la minuterie d'un intervalle ; un intervalle sans débordement la désarme : un module qui ne déborde jamais ne paie aucun réveil. `input.report_interval_ms` n'a pas de lecteur avant le troisième temps, et le §9 le dit. (e) Les points 64, 66, 68, 69 et 70 disent leur coût, leur lot et leur essai ; l'avertissement du point 18 (f) n'est écrit qu'une fois ; le point 33 renvoie au troisième temps. **Coût** : aucun. Lot : `entrees-L1` | §9, §14, amendement 8 points 62, 65, 66, 67 et 71 |
| 73 | **La surface publique de `t3dd_input`** (texte 1 de l'auteur, mineur 1 de la conformité courte du module ; **corrige** le point 16 et son bloc). **Restent publics**, en plus du bloc du point 16 : le module (`InputModule`, `InputModule::new`, `MODULE`, `WINDOW_RING`), `ProducerKind::platform`, et les codes de refus (`codes`). Leurs lignes sont sous « Lignes à poser » ; chacune a une raison. L'hôte d'une console construit son module avec les fabricants de son kit. La liste générée d'un jeu nomme `MODULE`. Le module `window` prend l'offre sous le nom `WINDOW_RING`. Une réalisation joue le jeu de conformité avec un producteur de kit, qu'elle construit par `ProducerKind::platform`. Un appelant compare le code d'un refus. **Deviennent internes à la crate** : `InjectionPort`, `InjectedEvent`, `InjectionId` et `InputError`. Aucun code hors de la crate ne peut obtenir une porte : `InputState` et `InjectionPort::new` sont internes. Aucun lot du design ne l'appelle de dehors : une injection vient toujours par `input.event.simulate`, et les essais d'`entrees-L2` qui injectent (`two_local_players_two_sources`, `input_replay_is_exact`, `injected_input_takes_the_real_path`) sont dans la crate. **`InjectionPort::devices`** : interne, réservé aux essais de la crate (`#[cfg(test)]`), comme `InjectionPort::push`. Aujourd'hui, seuls les essais les appellent ; la commande appelle `check`, puis `write`. Un client du dehors trouve un appareil injecté par `input.device.list`, au genre `injected`. Sont aussi internes les arguments et les résultats des commandes `input.*`, avec le module `commands`. C'est la règle de `gpu.md`, amendement 10 ligne 121 : un client du dehors lit le JSON des réponses, et une crate qui voudrait ces types les demande par un amendement. `t3dd_command` et `t3dd_ecs` sortent de `public-deps` quand plus rien de public ne vient d'eux (étape `crate-graph`). Dans le point 16, remplacer « `InjectionPort`, `InputProducer` et `PadPoller` » par « `InputProducer` et `PadPoller` ; les deux lignes d'`InjectionPort` du §4 sont retirées, la porte est interne à la crate (point 73) » ; remplacer « `InjectedEvent`, `InputError`, `InputProducerMaker` » par « `InputProducerMaker`, et les lignes du point 73 ». Dans le bloc du point 16, retirer les huit lignes qui vont de celle qui contient « pub struct InjectedEvent<'a> { pub kind: InputKind, pub code: u16 » à l'accolade qui ferme `impl InjectionPort`, juste avant la ligne qui contient « pub trait InputProducer: Send { fn run(&mut self, out: &mut ProducerRing, stop: &DedicatedContext) ». Dans le point 11, remplacer « un appel de `InjectionPort::push` par morceau, et un enregistrement par appel. Chaque morceau compte pour un événement de `input.inject.max_events`. Un morceau injecté est un texte entier, sans `TEXT_CONTINUES` (point 24) : un texte injecté est une suite de frappes. À la file pleine » par « une vérification, puis une écriture par morceau, à la porte d'injection, interne à la crate (point 73), et un enregistrement par morceau. Chaque morceau compte pour un événement de `input.inject.max_events`. Un morceau injecté est un texte entier, sans `TEXT_CONTINUES` (point 24) : un texte injecté est une suite de frappes. À la file pleine » ; et remplacer « `input.inject.max_events` ; coupez-le en plusieurs appels ; ou bien un morceau poussé seul par `InjectionPort::push` » par « `input.inject.max_events` ; coupez-le en plusieurs appels ; ou bien un morceau donné seul à la porte d'injection ». **Coût** : aucun, la visibilité seule. **Lot** : `entrees-L1`, retouches du second temps. **Essai** : aucun neuf ; le compilateur, `cargo doc` et l'étape `crate-graph` tiennent la surface. | §4, amendement 8 points 11 et 16, bloc du point 16 |
| 74 | **Un texte vide est refusé `input.missing_argument`** (texte 2 de l'auteur ; **précise** le point 11). Pour `kind = text`, un `text` vide est refusé `input.missing_argument`, avec le rang de l'événement ; rien n'est injecté, comme pour tout refus de l'appel (point 72 (a)). La porte d'injection refuse de même un morceau vide : aucun enregistrement de texte vide n'est jamais écrit, comme sur le chemin réel. Là, un texte vide que donne le système n'écrit rien (`ProducerRing::text`). Un texte vide n'est pas une frappe. L'accepter compterait un événement qui n'arrive jamais, et son appareil comme son genre passeraient sans être vérifiés. Écrit tel quel, il donnerait au lecteur un enregistrement que nul producteur réel n'écrit. Dans le point 11, remplacer « le genre `text` demande `text` » par « le genre `text` demande un `text` non vide ». **Coût** : un test de longueur par événement de texte, sur le fil de la commande, hors de l'image. **Lot** : `entrees-L1`, retouches du second temps. **Essai** : `the_commands_inject_touches_and_texts_and_name_their_refusals` joue un appel avec un texte vide, qui est refusé `input.missing_argument` sans rien injecter, et la porte refuse un morceau vide. La faute posée : le texte vide accepté. | §3.10, §9 (`input.event.simulate`), amendement 8 point 11 |
| 75 | **La borne d'un identifiant d'appareil donné en argument** (texte 3 de l'auteur ; **précise** le §9). Un identifiant d'appareil est le texte de sa poignée, `<case>v<génération>`, tel qu'`input.device.list` l'écrit. Sa plus grande longueur est `t3dd_base::RAW_HANDLE_TEXT_BYTES`, soit 21 octets. Elle est déclarée une fois, dans `crates/t3dd_base/src/handle.rs`, `Fixed (format)`, et vérifiée par `crates/t3dd_base/tests/fixed_values.rs`. Le calcul : deux nombres de 32 bits, d'au plus dix chiffres chacun (`4294967295`), et le `v`, soit 2 × 10 + 1. Le schéma des commandes la lit par une conversion vérifiée à la compilation : c'est une lecture, pas une seconde valeur. Au §9, ligne `input.device.get`, remplacer « un appareil : description, boutons tenus, axes, sommes » par « un appareil : description, boutons tenus, axes, sommes ; un identifiant d'appareil donné en argument (`id` ici, `device?` d'`input.state.get` et de chaque événement d'`input.event.simulate`) est le texte de sa poignée, `<case>v<génération>`, tel qu'`input.device.list` l'écrit, de 1 à `t3dd_base::RAW_HANDLE_TEXT_BYTES` octets (21) ; le schéma lit cette borne, et la vérification du registre refuse un texte plus long (`command.invalid_arguments`) avant la commande ». **Coût** : aucun, la borne était déjà vérifiée par le schéma. **Lot** : `entrees-L1`, second temps. **Essai** : `crates/t3dd_base/tests/fixed_values.rs` tient la valeur, et la conversion est vérifiée à la compilation. | §9 (`input.device.get`, `input.state.get`, `input.event.simulate`) |
| 76 | **`InputShared` et `InputRings` sont publics, alors que le point 16 les garde à la crate** (écart lu dans le code ; **précise** le point 16). La règle du point 16 tient. Ils ne passent en `pub(crate)`, avec les types que portent leurs seules signatures, que dans le lot où `InputRings::drain` a un appelant hors des essais, c'est-à-dire `entrees-L2` et son échantillonneur. D'ici là, `drain` n'est appelé que par les essais et par le jeu de conformité. Le rendre interne aujourd'hui en ferait du code mort pour le compilateur, et le dépôt refuse de le faire taire. Aucun autre lot ne les nomme. Ils ne sont pas au §4. Dans le point 16, remplacer « Les écrivains du tableau et de la table, `InputShared` et `InputRings` restent à la crate » par « Les écrivains du tableau et de la table, `InputShared` et `InputRings` restent à la crate (publics jusqu'à `entrees-L2`, qui les rend internes quand son échantillonneur appelle `drain`, point 76) ». **Coût** : aucun. **Lot** : `entrees-L2`. **Essai** : aucun ; le compilateur le tient. | §4, amendement 8 point 16 ; §14 (`entrees-L2`) |
| 77 | **Les fabricants d'un kit sont une liste statique** (écart lu dans le code ; **corrige** le point 20). Le module est une valeur statique (`MODULE`), et `InputModule::new` est une fonction constante. L'hôte d'une console fait donc son propre module statique avec la liste de ses fabricants. Ni allocation ni `Box`. Dans le point 20, remplacer « de la plateforme (`Vec<Box<dyn InputProducerMaker>>` » par « de la plateforme (`&'static [&'static dyn InputProducerMaker]`, par `InputModule::new`, une valeur statique comme `MODULE` ». **Coût** : aucun ; une allocation de moins à la construction. **Lot** : `entrees-L1`, second temps (le code le fait déjà). **Essai** : `platform_producer_plugs_in_without_engine_change`. | §3.20, §13.6, amendement 8 point 20 |
| 78 | **La porte d'injection travaille en deux temps, et la file pleine n'est pas une erreur de l'injection** (écart dit par l'auteur d'`entrees-L1`, lu dans le code ; **précise** le §4 et les points 63 et 73). `InjectionPort::check` vérifie un événement (son appareil, sa sorte, son élément, ses arguments) et fait son enregistrement une fois, sans rien écrire : ses refus sont ceux d'`InputError`. `InjectionCall::write` (l'appel ouvert par `InjectionPort::begin`, point 84) écrit ce que `check` a rendu (`CheckedInjection`), sans le vérifier une seconde fois : seule une file pleine l'arrête, avant toute écriture, et elle rend `QueueFull`. `InputError` n'a donc plus de variante `RingFull` (plus rien ne la construisait) : la file pleine est ce que rend l'écriture, et `input.event.simulate` la dit toujours par l'avertissement `input.ring_full` (point 63) ; rien ne change pour l'appelant. Tout cela est interne à la crate (point 73) ; les deux lignes du bloc du §4 suivent. **Coût** : aucun de plus ; une vérification par événement, jamais deux ; ni attente, ni allocation, ni verrou. Lot : `entrees-L1`. Essai : `injection_refuses_without_writing` | §4, amendement 8 points 63 et 73 |
| 79 | **L'heure donnée par `at_ns` est bornée** (zone C, M1 ; **précise** le §9 `input.event.simulate` et la table des heures du §3.9). **Le défaut** : `at_ns` n'a aucune borne. Un événement daté loin dans l'avenir reste en tête de la file, et chaque injection suivante est relevée à sa date. La file se remplit, et plus rien d'injecté n'arrive jusqu'au redémarrage du module ; sa touche, elle, est tenue tout de suite. **La règle** : un `at_ns` plus loin que `input.inject.time_window_ms` de l'instant d'acceptation de l'appel, avant ou après, est **refusé** `input.time_out_of_range`. L'instant d'acceptation est l'horloge du moteur lue une fois par appel, déjà lue aujourd'hui. Le message dit cet instant, pour qu'un rejeu recale ses heures : « l'événement {at} de l'appel est refusé : son `at_ns` est à plus de `input.inject.time_window_ms` de l'acceptation de l'appel ({now} ns sur l'horloge du moteur), avant ou après ; `at_ns` compte en nanosecondes de l'horloge du moteur ». Le refus se range parmi les refus nommés de l'événement (point 72 (a), qui ne fixe pas l'ordre à l'intérieur d'un événement), et rien de l'appel n'est injecté. **Une date passée dans la fenêtre** est admise. L'acceptation et la frontière lisent la même horloge du moteur : une pause ou un ralenti de la simulation n'étire pas la fenêtre ; une piste des entrées en pause ne prend rien, et ses injections attendent sa reprise, quelle que soit leur date. La frontière suivante la remet, à son heure relevée à celle de l'injection prise avant elle (point 4 (b)). Elle n'attend rien et ne retient rien. **Refuser plutôt que ramener** : ramener la date à l'acceptation changerait en silence le rythme d'un rejeu, et cacherait la faute d'unité ou d'horloge qui la cause. Ce que font les autres outils d'entrées simulées : aucun ne tient un événement jusqu'à une date lointaine. `SendInput` de Windows garde l'heure donnée comme une simple étiquette et remet l'événement tout de suite (W-K1). uinput sous Linux ignore l'heure que donne l'appelant (W-K2). Les actions de WebDriver ne connaissent que des durées relatives, des pauses entre des pas (W-K3). Notre `at_ns` range un rejeu au bon pas du moteur : il garde donc sa date, mais dans une fenêtre bornée. **Une file déjà retenue quand la fenêtre baisse en marche** : ce qui est déjà accepté garde sa date. Cela dure au plus l'ancienne fenêtre, donc au plus une minute (la borne haute du réglage). `module.disable`, puis un rallumage, la vide tout de suite. La frontière ne revérifie pas la fenêtre. La règle « tête au-delà de l'instant de la frontière plus la fenêtre » remettrait trop tôt un événement juste et daté au bord, accepté après l'instant de la frontière. Elle coûterait aussi une lecture par pas. **Coût** : avant, rien. Après, par événement qui donne `at_ns`, un écart absolu et une comparaison, sur le fil de la commande, hors de l'image. Aucune lecture d'horloge de plus, rien à la frontière. **Prise d'effet** : au point de service suivant, comme `input.inject.max_events`. Le réglage est copié dans l'état des commandes, dans l'ensemble de l'injection, sans opération atomique. Dans la table des heures du §3.9, ligne de l'injection, remplacer « ou celle que l'appel donne (rejeu d'une suite enregistrée) » par « ou celle que l'appel donne (rejeu d'une suite enregistrée), à au plus `input.inject.time_window_ms` de l'acceptation, avant ou après, sinon l'appel est refusé `input.time_out_of_range` (amendement 8 point 79) ». Au §9, ligne `input.event.simulate`, remplacer « ses refus nommés (`input.unknown_code`, `input.unknown_device`, `input.kind_not_injectable`, `input.missing_argument`), et, pour un texte » par « ses refus nommés (`input.unknown_code`, `input.unknown_device`, `input.kind_not_injectable`, `input.missing_argument`, `input.time_out_of_range`, `input.value_out_of_range`), et, pour un texte ». Dans le point 72 (a), remplacer « ses refus nommés (`input.unknown_code`, `input.unknown_device`, `input.kind_not_injectable`, `input.missing_argument`) et, pour un texte » par « ses refus nommés (`input.unknown_code`, `input.unknown_device`, `input.kind_not_injectable`, `input.missing_argument`, `input.time_out_of_range`, `input.value_out_of_range`) et, pour un texte ». Dans le bloc du point 16, remplacer « pub static ALL: &[&ErrorCode];   // the eight above, declared by the module » par « pub static ALL: &[&ErrorCode];   // the ten above, declared by the module (amendment 8, point 79 and point 82) ». Les deux lignes `error_code!` neuves sont sous « Lignes à poser ». Le réglage neuf, `input.inject.time_window_ms`, est au §9. **Essai** : `injected_time_outside_the_window_is_refused`. Il joue `u64::MAX`, une date en microsecondes au lieu de nanosecondes (l'horloge de l'essai posée au-delà de deux fenêtres : plus tôt, une telle date tombe dans la fenêtre), et une date à une milliseconde au-delà de la fenêtre, dans l'avenir comme dans le passé : chacune est refusée `input.time_out_of_range`, rien n'est écrit (ni file, ni case) et le message porte l'instant d'acceptation. Une date au bord de la fenêtre passe. Après le refus de `u64::MAX`, une injection sans date est remise au pas suivant. La faute posée : aucun contrôle (la tête à `u64::MAX` retient l'injection suivante). **Lot** : `entrees-L1`, corrections du second tour, avec ses lignes de `docs/manual/input.md`, section Injecting input (la borne de `at_ns` et l'instant que son refus donne, celle des valeurs, les deux codes neufs, la ligne de la file d'injection dans `input.status`), et la ligne du manuel (« Ce que l'auteur change »). | §3.9 (table des heures), §9 (`input.event.simulate`, réglages), amendement 8 points 16 et 72 (a) |
| 80 | **La ligne `injection` d'`input.status` dit l'état de la file** (zone C, M2 ; **précise** le §9 `input.status` et accorde en place le point 18 (g)). **Le défaut** : la ligne est lue dans les comptes d'un producteur, que la porte d'injection n'écrit jamais. Elle dit toujours « fermé, 0, 0, 0 », et la file pleine n'y est jamais comptée. **La règle** : la ligne de la file d'injection a ses propres sources, tous des comptes qui ne publient rien d'autre. Ils sont lus hors de l'image par la commande, en relâché, et ne forment pas une photo d'un instant. (a) `open` : vrai dès que la porte s'ouvre. Le module écrit `open` dans les comptes du producteur `Injection` à l'ouverture de la porte : une écriture relâchée, une fois par allumage. (b) `free_slots` : la capacité de la file moins sa longueur (`BoundedQueue::len`, un regard dans l'ordre total du type), au moment de la commande. (c) `pushed` : `injections_accepted` (point 8), le compte qui existe déjà, celui que lit aussi la frontière (point 81). Aucune écriture de plus par injection. (d) `overflowed` : les événements d'un appel que la file pleine n'a pas pris, celui qui n'a pas tenu et ceux qui le suivaient (point 63). L'appel les ajoute d'une seule addition atomique relâchée, sur le chemin du refus seulement, dans `overflowed` des comptes du producteur `Injection`. Ce mot a sa ligne de cache à lui, et la frontière ne le lit jamais : la file n'a pas de lecteur de débordement. Plusieurs fils peuvent l'écrire, d'où l'addition et non une écriture simple. (e) `time_raised` : les heures que la frontière relève en prenant la file (point 4 (b)). Elle les compte dans un compte à elle, et publie ce compte par une écriture relâchée à la fin d'un pas qui a pris une injection, seulement s'il a changé, comme `consumed`. (f) `time_source` vaut `command` pour cette ligne : l'heure est celle de l'acceptation, ou celle de `at_ns` (point 79). (g) `stamp_rejected`, `refused_device`, `refused_element`, `touch_points_full` et `touch_unknown_finger` valent 0 pour cette ligne, et la doc du champ le dit : les refus d'une injection sont rendus à son appelant, jamais comptés. **Coût** : par injection qui passe, rien de plus. Par appel arrêté à la file pleine, une addition atomique. À la frontière, rien quand rien n'est injecté ; à un pas qui a pris une injection, une comparaison locale et au plus une écriture relâchée. Par `input.status`, quatre lectures relâchées et le regard de la longueur, hors de l'image. Au §9, ligne `input.status`, remplacer « producteurs (état, places libres, débordements, source d'heure, heures refusées), échantillonneur » par « producteurs (état, nom du chemin d'un kit, places libres, débordements, source d'heure, heures refusées, heures relevées, événements refusés pour leur appareil ou leur élément, doigts au-delà des places ; pour la file d'injection : la porte ouverte, ses places libres, les injections acceptées, les événements que la file pleine n'a pas pris, les heures relevées par la frontière, et la source d'heure `command`, amendement 8 point 80), échantillonneur ». **Essai** : `status_tells_the_injection_queue`. Dix injections, puis `input.status` : `open` vrai, `pushed` vaut 10, `free_slots` vaut la capacité moins 10. Une file de quatre places et un appel de six : `overflowed` vaut 2, avec l'avertissement `input.ring_full`. Un pas qui prend la file : `free_slots` revient à la capacité. Une date relevée : `time_raised` vaut 1. La faute posée : la ligne lue dans les comptes d'un producteur. **Lot** : `entrees-L1`, corrections du second tour. | §9 (`input.status`), amendement 8 points 8 et 18 (g) |
| 81 | **La frontière ne touche la file d'injection que si une injection a été comptée** (zone A, F1, avec la lecture de la zone C ; **corrige** le coût du point 8). **Le défaut** : à chaque pas, même quand rien n'est injecté, la frontière fait un `pop` sur la file vide. Avec `crossbeam-queue` 0.3.14, ce `pop` lit la tête, puis l'estampille de la place en acquisition, puis passe une barrière `SeqCst` (`mfence` sur x86, `dmb ish` sur ARM) et lit la queue, sur le fil de l'image. Pire, une place réservée mais pas encore écrite fait **tourner** ce `pop` en attente (`backoff.spin`) jusqu'à ce que l'écrivain la finisse, et cela même quand un seul fil injecte. **La règle** : au début de `drain`, et seulement si la porte d'injection est ouverte, la frontière lit `injections_accepted` en acquisition, une fois par pas : c'est `prêtes`. Elle tient `tirés`, les enregistrements qu'elle a tirés de la file depuis l'allumage. Ce n'est pas un compte neuf : c'est son compte des enregistrements remis ou jetés (point 61), plus un si elle tient une tête. Elle ne fait un `pop`, au début comme après chaque injection remise, que si `tirés` < `prêtes`. Une injection comptée pendant le pas attend le suivant, ce que `drain` dit déjà d'une injection qui vient pendant l'appel. **Preuve courte.** (1) *Rien ne se perd* : chaque écrivain fait `injections_accepted` + 1 juste après une entrée réussie dans la file, sans chemin de sortie entre les deux (point 8). Chaque valeur du compte finit donc par être lue par un pas. (2) *Un pop gardé trouve toujours un enregistrement* : quand la frontière lit `prêtes` = a, les a entrées dans la file arrivent-avant sa lecture. Toutes les écritures de ce compte sont des lectures-écritures en libération : chacune prolonge la suite de libération des précédentes, et la lecture en acquisition qui voit a se synchronise avec les a. La file tient donc au moins a − `tirés` places prises, et le `pop` ne rend jamais « vide ». S'il le rendait quand même, la frontière ne remet rien et réessaie au pas suivant, sans paniquer. (3) *Au plus un pas de retard* : une injection comptée avant la lecture du pas n est prise au pas n, si son heure et son rang sont dus. Comptée après, elle est prise au pas n + 1. (4) *L'ordre ne change pas* : la file est lue dans le même ordre, seulement moins souvent ; la correction du point 8 lit toujours ses deux comptes comme avant. **Ce que la règle retire de plus** : avec un seul écrivain, la frontière ne rencontre plus jamais une place réservée et non écrite, puisque le compte de l'écrivain vient après l'estampille de sa place. Le `pop` ne tourne donc plus. Avec deux écrivains en même temps, il le peut encore : point 87. **Coût** : avant, par pas sans injection, un `pop` (trois lectures et une barrière `SeqCst`). Par pas qui prend k injections, k + 1 `pop`, le dernier échoue et paie la barrière. Après, par pas sans injection, une lecture en acquisition (`mov` sur x86, `ldar` sur ARM) d'une ligne qui reste en cache tant que rien n'est injecté, et une comparaison. Aucun accès aux lignes de la file. Par pas qui prend k injections, k `pop`, aucun qui échoue. Dans le point 8, remplacer « **Coût** : rien quand rien n'est injecté, aucune lecture de plus à la frontière. Par injection, trois opérations atomiques de plus sur le fil qui sert la commande, hors de l'image. » par « **Coût** : quand rien n'est injecté, une lecture en acquisition de `injections_accepted` par pas à la frontière, et aucun accès à la file (point 81). Par appel, deux opérations atomiques sur `injections_in_flight` et une réservation des numéros (point 84) ; par injection, une opération atomique (`injections_accepted` + 1) ; sur le fil qui sert la commande, hors de l'image. ». Au §6, ligne « échantillonner à la frontière », remplacer « aucun enregistrement : une lecture d'index par anneau » par « aucun enregistrement : une lecture d'index par anneau, et une lecture du compte des injections acceptées (amendement 8 point 81) ». Les trois lignes du tableau des coûts de l'amendement 8 sont accordées en place. **Essai** : `uncounted_injection_waits_for_its_count`. L'essai pousse un enregistrement dans la file sans `injections_accepted` + 1, comme un écrivain entre son entrée et son compte : `drain` ne remet rien et la file le garde. Après le compte, le `drain` suivant le remet. La faute posée : le `pop` à chaque pas. Les essais `concurrent_injections_agree_within_one_step`, `finished_injection_is_never_undone` et `input_path_allocates_nothing` passent sans changement. **Lot** : `entrees-L1`, corrections du second tour (`ring.rs`). | §6, amendement 8 point 8, tableau des coûts de l'amendement 8 |
| 82 | **Les valeurs d'un événement injecté sont bornées** (zone C, F1). **Le défaut** : `value` n'a aucune borne. `1e300` donne un axe infini, et un mouvement qui sature la somme et la fait sauter d'autant. **La règle** : `check`, à la commande, refuse **`input.value_out_of_range`** (un code neuf), sans rien ramener. (a) Un axe absolu doit avoir sa valeur dans −1 à 1. C'est la constante de format `AXIS_VALUE_MOST` = 1 (`Fixed (format)` : l'étendue d'un axe absolu sur le tableau, celle du chemin commun, gilrs, W-K4 ; les producteurs des autres chemins y ramènent leurs valeurs, dans leurs lots). (b) Un mouvement ou une molette doit avoir chacune de ses deux valeurs, en valeur absolue, au plus à `input.inject.max_motion` unités de l'appareil, un réglage neuf, déclaré au §9. (c) Un toucher doit avoir chacune de ses deux positions finie (`f64::is_finite`), rien de plus : la charge d'un toucher garde sa position en `f64`, et une position hors de la fenêtre est réelle (point 92). (d) Une touche ou un bouton : toute valeur (JSON ne porte ni infini ni « pas un nombre »). Le message dit l'élément et sa borne : « l'événement {at} de l'appel est refusé : sa valeur dépasse ce que son genre admet (un axe de −1 à 1, un mouvement d'au plus `input.inject.max_motion`, une position finie) ». **Coût** : avant, rien. Après, au plus deux comparaisons par événement, sur le fil de la commande, hors de l'image. Le réglage est copié dans l'état des commandes au point de service, comme `input.inject.max_events`. **Essai** : `injected_values_are_bounded`. Un axe à 1,5, puis à `1e300` ; un mouvement au-delà de la borne ; une position de toucher infinie, essayée par `value_fits` (le JSON n'en porte pas) : chacun est refusé `input.value_out_of_range`, sans rien écrire. Aux bornes exactes, ils passent. La faute posée : aucun contrôle (l'axe du tableau devient infini). **Lot** : `entrees-L1`, corrections du second tour. | §3.10, §9 (`input.event.simulate`, réglages) |
| 83 | **La longueur de `text` est bornée par le schéma** (zone C, F5). **Le défaut** : `text` n'a aucune borne déclarée. Un texte de plusieurs mégaoctets est lu, puis découpé, avant d'être refusé. **Ce que borne déjà le transport** : un message entier, à `link.max_message_bytes` et `mcp.max_message_bytes`, 64 Mio chacun (`commandes.md` §9.4, amendement 28 point 2). C'est la borne de ce qui est lu avant toute vérification. **La règle** : `text` porte `length(0..=TEXT_ARG_MAX_BYTES)`, une borne que le registre compte en caractères (`docs/manual/reflection.md`) ; un texte de plus de caractères que ce produit a plus d'octets encore, et la borne ne refuse donc toujours rien qui aurait pu passer, avec `TEXT_ARG_MAX_BYTES` = `INJECT_MAX_EVENTS_MOST` × `TEXT_PIECE_BYTES` = 65 536 × 35 = 2 293 760 octets. Ce n'est pas une valeur neuve : c'est le produit de deux bornes déclarées, calculé et vérifié à la compilation. `INJECT_MAX_EVENTS_MOST` est la borne haute déclarée d'`input.inject.max_events`, qu'elle déclare une seule fois et que la plage du réglage lit, comme `RING_RECORDS_MOST`. Au-delà de ce produit, aucun appel ne peut porter le texte, puisqu'il demande toujours plus de morceaux qu'un appel n'en injecte : la borne ne refuse rien qui aurait pu passer. **Laquelle vaut** : la borne du schéma, plus petite que celle du transport. La vérification du registre refuse un texte plus long, `command.invalid_arguments`, avant la commande, sans aucun morceau fait. Entre la valeur courante d'`input.inject.max_events` et la borne du schéma, `input.text_too_long` reste rendu par la commande (point 72 (a)). La borne basse est 0, et non 1 : un texte vide reste refusé `input.missing_argument` par la commande (point 74), et non par le schéma. **Coût** : un compte des caractères et une comparaison par texte, dans la vérification du registre, hors de l'image. **Essai** : `text_argument_bound_reads_its_two_bounds`. Un texte de `TEXT_ARG_MAX_BYTES` + 1 octets est refusé `command.invalid_arguments` avant la commande. Un texte vide reste `input.missing_argument`. La borne égale le produit, par une assertion à la compilation. La faute posée : `length(1..=…)` (le texte vide refusé par le schéma), ou une borne écrite en chiffres. **Lot** : `entrees-L1`, corrections du second tour. | §9 (`input.event.simulate`), amendement 8 points 72 (a) et 74 |
| 84 | **Un appel tient une seule fois le compte des injections en vol, et réserve ses numéros d'un coup** (zone C, F3 ; **précise** le point 8). **La règle** : le point 8 permet un compte en vol par appel. Sa garantie ne demande qu'une chose : qu'une écriture de case soit couverte par le compte en vol entre son début et sa fin. Un compte tenu pour l'appel entier couvre chacune. `InjectionPort::begin` ouvre l'appel. Il fait `injections_in_flight` + 1 en libération, et réserve les numéros de l'appel par une seule addition relâchée de N sur le compte des numéros. `InjectionCall::write` écrit chaque injection : la file, puis `injections_accepted` + 1 en libération, puis la case. La fin de l'appel, quel que soit le chemin (file pleine comprise), fait `injections_in_flight` − 1 en libération. **Ce que cela change** : la correction des cases injectées attend la fin de l'appel, et non la fin de chaque injection. Un appel est borné par `input.inject.max_events`, sur le fil de la commande, hors de l'image. La garantie du point 8 devient : au plus un pas après la fin de l'appel et la remise de sa dernière injection. La remise des enregistrements, elle, ne l'attend pas : elle suit `injections_accepted` (point 81). **Ce que voit l'arrêt du module pendant un appel long** : rien de neuf. L'appel tient l'état du module, une ressource du monde de la piste (`with_module_state`), jusqu'à sa fin. Le compte en vol n'est lu que par la frontière, et rien de l'arrêt ne l'attend. **Coût** : avant, par appel de N événements, 4N opérations atomiques sur la ligne partagée des comptes (le numéro, deux fois le compte en vol, le compte des acceptées). Après, N + 3 : 3(N − 1) de moins. Dans le point 8, remplacer « **L'écrivain d'une injection** fait, dans cet ordre : `injections_in_flight` + 1 ; l'écriture dans la file ; si elle passe, » par « **L'écrivain d'un appel** fait, dans cet ordre : `injections_in_flight` + 1 et la réservation des numéros de l'appel, une fois pour l'appel ; puis, pour chaque injection : l'écriture dans la file ; si elle passe, ». Dans le point 8, remplacer « comme aujourd'hui) ; puis `injections_in_flight` − 1. » par « comme aujourd'hui) ; enfin, l'appel fini, quel que soit son chemin, `injections_in_flight` − 1, une fois pour l'appel (point 84). ». Dans le point 8, remplacer « **Ce qui est garanti** : le bit tenu et l'axe d'un appareil injecté rejoignent l'ordre de la file au plus un pas après la remise de la dernière injection. » par « **Ce qui est garanti** : le bit tenu et l'axe d'un appareil injecté rejoignent l'ordre de la file au plus un pas après la fin de l'appel qui l'a écrite et la remise de sa dernière injection (point 84). ». Au §4, remplacer « pub(crate) fn write(&self, checked: &CheckedInjection<'_>, queued: impl FnOnce()) -> Result<InjectionId, QueueFull>; } » par « pub(crate) fn begin(&self, events: usize) -> InjectionCall<'_>; } ». Les lignes d'`InjectionCall` sont sous « Lignes à poser ». **Essai** : `one_flight_per_call_defers_the_correction`. L'essai ouvre un appel de deux événements sur la même touche et fait un `drain` entre les deux écritures : la correction est reportée. Après la fin de l'appel, le `drain` suivant corrige. Les numéros de l'appel se suivent. La faute posée : le compte en vol rendu entre deux événements (le `drain` du milieu corrigerait). **Lot** : `entrees-L1`, corrections du second tour. | §4, amendement 8 point 8 |
| 85 | **Les numéros d'injection ont des trous** (zone C, N3 ; **précise** le point 84). **La règle** : un `InjectionId` est unique dans la vie du module, et croissant dans un appel. Les numéros réservés d'un appel que la file pleine arrête ne servent pas, et ceux d'appels concurrents peuvent se croiser. Ce n'est pas un rang. La doc d'`InjectionId` le dit, au lieu de « son ordre parmi les injections ». **Coût** : aucun. **Essai** : `one_flight_per_call_defers_the_correction` (les numéros d'un appel se suivent), et `status_tells_the_injection_queue` (après une file pleine, le premier numéro de l'appel suivant laisse le trou). **Lot** : `entrees-L1`, corrections du second tour. | amendement 8 point 73 |
| 86 | **Le jeu de conformité refuse aussi GameController** (zone C, N1 ; **précise** le point 55 (d)). **La règle** : `check_producer` refuse tout producteur qui écrit sur le fil principal, sans fil à lui : `Window` et `GameController` (point 26 : les anneaux du fil principal gardent le focus dans une variable du fil). Sa doc ne nomme que gilrs, les entrées brutes et le kit d'une console. GameController s'essaie avec son chemin, au lot `entrees-L4`, par `game_controller_releases_on_focus_loss`. À un avis de perte du focus, le fil principal appelle `set_process_focus(false)`, puis `focus_lost` sur l'anneau `Window` et sur celui de GameController : chaque touche tenue est relâchée, et aucun appui n'est écrit tant que le focus n'est pas revenu. La faute posée : `focus_lost` oublié sur l'anneau de GameController. Dans le point 55 (d), remplacer « `check_producer` refuse `ProducerKind::Window` par un échec nommé. » par « `check_producer` refuse `ProducerKind::Window` et `ProducerKind::GameController` par un échec nommé : tous deux écrivent sur le fil principal (point 26 ; amendement 8 point 86). ». **Coût** : une comparaison de plus, dans un essai. **Essai** : `conformance_refuses_main_thread_producers` (`Window` et `GameController` refusés par leur nom). **Lot** : `entrees-L1`, corrections du second tour ; `entrees-L4` pour l'essai de GameController. | §12, §14 (`entrees-L4`), amendement 8 point 55 |
| 87 | **L'attente qui reste à la frontière, rare, écrite aux risques** (vu en lisant le code de la file pour le point 81). **Le fait** : le `pop` de `crossbeam-queue` 0.3.14 tourne en attente quand la place de tête est réservée par un écrivain qui ne l'a pas encore écrite. Après le point 81, cela ne peut plus arriver qu'à une condition : deux écrivains injectent en même temps, le premier a réservé sa place sans l'écrire encore, et le second a fini et compté la sienne. L'attente dure le temps que le premier finisse sa copie de 64 octets, sauf si le système l'interrompt à cet endroit. **Ce qui la lèverait** : une lecture de la file qui rend « pas encore » sur une place réservée et non écrite, au lieu d'attendre. C'est une demande à `core.md`, pour `BoundedQueue`. La frontière la prendrait sans autre changement : la place reste à prendre au pas suivant. **Écartés** : un tour d'écrivain partagé par les fils des commandes, qui serait un verrou entre eux, contraire au §5. Ne lire la file que lorsque aucun écrivain n'est en vol, ce qui ferait attendre la remise tant qu'un agent injecte sans cesse. **Coût** : aucun aujourd'hui. Une ligne neuve est au §13.2. Au §13.6, à `core.md` : « `BoundedQueue` : une lecture qui ne tourne jamais en attente, qui rend la valeur prête en tête, ou rien si la tête est vide ou réservée et pas encore écrite ; demandée par `presentation.md` amendement 8 point 87 ». **Essai** : aucun tant que la lecture n'existe pas ; avec elle, `reserved_head_never_spins` dans `t3dd_collections`. **Lot** : celui de `core.md` qui la donne, puis une ligne dans `ring.rs`. | §13.2, §13.6 |
| 88 | **Le module ne revérifie pas les bornes des réglages** (zone B, F1). **La règle** : la garantie du registre suffit. `PrepareContext::settings` ne donne que des valeurs résolues par le registre, et le registre tient chacune dans ses bornes déclarées (`reglages.md`). Revérifier, ce serait relire une seconde fois une borne qui vit déjà à un seul endroit. Les seuls refus de la préparation restent les conversions que les types demandent (`NonZero`, des cases au-delà du numéro d'une case). Dans les bornes, elles ne se produisent jamais. La doc d'`out_of_bounds`, déjà réécrite par la zone B, le dit : seul un hôte qui donnerait des valeurs que le registre n'a pas vues verrait ce refus. Un tel hôte sort du contrat des modules (`core.md`). **Coût** : aucun. **Essai** : aucun neuf. **Lot** : aucun ; le texte est fait. | §9 (Réglages), amendement 8 |
| 89 | **L'anneau de la fenêtre n'est ouvert que si un module le prend** (zone B, F3 ; **précise** l'amendement 7 point 1). **La règle** : sa préparation n'ouvre l'anneau de `Window` et ne fait l'offre `window_ring` que si un module présent déclare `takes("input", "window_ring")`. Un outil sans fenêtre ne réserve donc ni ses `input.ring_records` × 64 octets ni ses places de doigts : un module choisi n'a pas à payer une part dont rien ne se sert (DEC-101). Il faut que `PrepareContext` dise si une offre a un preneur parmi les modules présents. L'hôte tient déjà leurs déclarations : c'est une recherche à la préparation. Au §13.6, à `core.md` : « `PrepareContext::offer_taken(name) -> bool` : vrai quand un module présent déclare prendre cette offre ; demandé par `presentation.md` amendement 8 point 89 ». D'ici là, `entrees-L1` ouvre l'anneau comme aujourd'hui : la fenêtre le prend, sur le chemin de la première fenêtre. **Coût** : avant, l'anneau réservé à chaque allumage, hors de l'image, rien pendant le jeu. Après, une recherche à la préparation, et rien dans un hôte sans fenêtre. **Essai** : `window_ring_opened_only_when_taken` (un hôte sans `window` : `input.status` dit l'anneau de la fenêtre fermé). **Lot** : le troisième temps d'`entrees-L1`, si `core.md` a donné la lecture ; sinon, une ligne neuve de `docs/plan/P2-lots.md`, que l'agent qui conduit ajoute en versant l'amendement de `core.md`, avec l'essai `window_ring_opened_only_when_taken`. | §13.6, amendement 7 point 1 |
| 90 | **Ce qui bouge face au design validé**, en entier. (a) Deux réglages neufs : `input.inject.time_window_ms` et `input.inject.max_motion`, soit 98 réglages, dont 35 `input.*`. (b) Deux codes de refus neufs : `input.time_out_of_range` et `input.value_out_of_range` ; `ALL` en compte dix. (c) Une constante de format interne à la crate (`AXIS_VALUE_MOST`), et deux bornes internes, dont la seconde est lue de la première et de `TEXT_PIECE_BYTES`. (d) Sur le chemin de l'image, une lecture en acquisition par pas au lieu d'un `pop` et de sa barrière ; rien d'autre ne s'ajoute. (e) Deux demandes à `core.md` (points 87 et 89). Aucun lot neuf, aucune dépendance neuve, aucun verrou, aucune allocation de plus. | amendement 8 point 18 (j) |
| 91 | (conformité des points 79 à 90 : conforme après retouches, aucun bloquant) Ce qu'elle accorde, en place : (a) les lignes de code des points 79 à 84 sont posées dans le bloc de la surface publique (point 16) : les deux codes de refus neufs, `INJECT_MAX_EVENTS_MOST`, `TEXT_ARG_MAX_BYTES`, `AXIS_VALUE_MOST`, `InputInjectSettings` avec ses deux réglages de plus, `injection_status`, et `InjectionCall`, l'appel ouvert par `InjectionPort::begin` ; (b) les sept essais neufs sont au critère de fin d'`entrees-L1`, et l'essai de GameController à celui d'`entrees-L4` ; (c) la borne d'un texte se compte en caractères dans le registre, ce qui ne refuse rien qui aurait pu passer ; (d) l'acceptation et la frontière lisent la même horloge du moteur : une pause ou un ralenti n'étire pas la fenêtre des dates ; (e) les comptes : 98 réglages, dont 35 `input.*` ; (f) les lignes du manuel sont nommées ; l'anneau de la fenêtre ouvert seulement s'il est pris attend une ligne neuve du plan, avec l'amendement de `core.md`. Aucun code ne change de ce fait. Lot : `entrees-L1` | points 16, 18, 78 à 90, §9, §14 |
| 92 | **La position d'un toucher simulé n'a que la borne de son format** (zone 1, F1 ; **corrige** le point 82 (c)). **Le défaut** : le point 82 (c) borne la position à `f32::MAX`, « la charge d'un toucher est en `f32` ». C'est faux : `InputRecord::touch` écrit la position en `f64`. `input.event.simulate` refuse donc un toucher à `1e39` que l'enregistrement garderait. **La règle** : chacune des deux positions d'un toucher doit être finie (`f64::is_finite`), rien de plus. Il n'y a pas d'autre borne vraie. La charge garde un `f64`. Une position hors de la fenêtre est réelle : un doigt qui sort de la fenêtre en donne une, que le chemin réel écrit aussi. Et aucune somme ne se replie sur une position, à la différence d'un mouvement (point 82 (b)). Un lecteur qui veut une position dans la fenêtre la teste lui-même, comme pour une entrée réelle. Le JSON ne porte ni infini ni « pas un nombre ». Le contrôle ne vaut donc que pour un appelant dans le processus qui ferait ses arguments lui-même. Il coûte autant qu'avant et garde la case sûre. Refus : `input.value_out_of_range`, inchangé. Le commentaire de `value_fits` dit cette raison. **Coût** : avant, deux valeurs absolues et deux comparaisons par toucher ; après, deux tests de finitude, sur le fil de la commande, hors de l'image. Dans le point 82, remplacer « (c) Un toucher doit avoir chacune de ses deux positions finie une fois écrite en `f32`, au plus `f32::MAX` en valeur absolue (`Fixed (format)` : la charge d'un toucher est en `f32`). » par « (c) Un toucher doit avoir chacune de ses deux positions finie (`f64::is_finite`), rien de plus : la charge d'un toucher garde sa position en `f64`, et une position hors de la fenêtre est réelle (point 92). ». Dans le point 82, remplacer « ; une position de toucher à `1e39` : chacun est refusé » par « ; une position de toucher infinie, essayée par `value_fits` (le JSON n'en porte pas) : chacun est refusé ». **Essai** : `injected_values_are_bounded` change sur deux points. Une position à `1e39` passe, et l'enregistrement la rend telle quelle. Une position infinie, puis « pas un nombre », donnée à `value_fits`, est refusée. La faute posée : la borne `f32::MAX` remise, qui refuse `1e39`. **Lot** : `entrees-L1`, corrections du troisième tour. | amendement 8 point 82 (c) |
| 93 | **Un refus de la préparation dit sa cause dans son texte fixe, jamais dans un argument** (zone 2, F2 et T3 ; **précise** le point 88). **Le défaut** : `thread_refused` et `unnamed` mettent le texte de l'erreur d'origine dans un argument de message. Or un message n'en garde que 47 octets, et moins s'il porte d'autres arguments (six places de 8 octets, `MESSAGE_ARGS_SLOTS`, moins l'octet de la longueur). Le vrai refus des places de fils fait 77 octets, et il perd le nom du réglage `task.max_dedicated_threads`. Le conseil « raise task.max_dedicated_threads » est faux quand le système refuse le fil (`ThreadSpawnFailed`) ou que l'ordonnanceur s'arrête (`Stopping`). **La règle** : c'est la forme que suit déjà `refused` de `commands/inject.rs`. Un refus de la préparation choisit son message selon la variante de l'erreur d'origine. Il écrit la cause dans le texte fixe, garde le code d'origine, et ne met en argument que des valeurs courtes et bornées. (a) `TooManyThreads` : « the preparation of the module input could not start the thread of a producer of the kit: every place for the dedicated threads is taken (task.max_dedicated_threads) », avec le conseil « raise task.max_dedicated_threads, or give the module fewer producers of a kit ». (b) `ThreadSpawnFailed` : « … : the system or the provider refused a new thread », sans conseil de réglage ; la raison du fournisseur (`reason`, un texte statique) suit en dernier et seul argument : sa coupure éventuelle est marquée et ne touche que sa fin, la cause restant entière dans le texte fixe. (c) Toute autre variante (`Stopping`, `OwnerRevoked`, …) : « … : the scheduler refused it; its code says why », sans conseil. (d) `unnamed` suit la même forme, une phrase fixe par variante de l'erreur de nom. Le texte qui tient aujourd'hui (33 octets) ne justifie pas un argument qui couperait le jour où il grandit. **Ce qui part vers `core.md`** : la proposition de l'auteur, complétée pour que rien ne coupe le texte. Au §13.6, à `core.md`, demande (7) : « l'hôte des modules garde l'erreur entière d'une préparation refusée, son code, son message (texte fixe et arguments) et son champ, telle que le module l'a rendue, sans la recopier en argument d'un message à lui (un argument se coupe à 47 octets) ; il la rend dans `module.start_failed`, le changement enregistré, `module.stopped` et `module.status`, en plus de `module.step_failed` ; demandé par `presentation.md` amendement 8 point 93 ». Une erreur du moteur est petite (sous le seuil des grosses erreurs de `t3dd_base`), gardée une fois par allumage refusé, hors de l'image. **Coût** : avant, une allocation (`to_string`) par refus ; après, aucune, sur ce seul chemin d'échec. **Essai** : `a_refusal_of_the_preparation_keeps_the_text_of_its_cause` est refait avec les erreurs vraies. `TooManyThreads` porte le texte de `t3dd_tasks` ; son message nomme `task.max_dedicated_threads` et donne le conseil. `ThreadSpawnFailed`, avec la raison du système, et `Stopping` donnent chacun leur message, sans conseil de réglage. Aucun argument n'est coupé : la marque de coupure du message est fausse (la raison de 50 octets du fournisseur sans fil attend la demande du point 101 à `ordonnanceur.md`). Les fautes posées : la cause remise en argument (le nom du réglage coupé), et le conseil du réglage donné à un refus du système. **Lot** : `entrees-L1`, corrections du troisième tour ; puis le lot de `core.md` qui garde l'erreur. | §13.6, amendement 8 point 88 |
| 94 | **Ce qu'un agent lit d'`input.event.simulate`** (zone 2, hors zone F ; zone 1, S2 et F2 ; **précise** le §9). **Les défauts** : (1) la liste `errors(...)` de la commande ne nomme ni `input.time_out_of_range` ni `input.value_out_of_range`. Le catalogue, servi par le terminal, MCP et UTCP, ne les dit donc pas à un agent. (2) Le refus d'un appareil nommé ne dit plus le rang de l'événement, alors que tout autre refus de l'appel le dit (point 72 (a)). (3) Le manuel ne dit ni la borne d'une position de toucher (point 92), ni la source d'heure `command` de la ligne d'injection d'`input.status` (point 80). **La règle** : chaque commande déclare dans son catalogue chacun des codes de refus et d'avertissement de son module que sa ligne du §9 nomme, et rien d'autre. Les codes généraux du registre (`command.*`) sont déclarés par le registre. Le refus d'un appareil nommé porte le rang et l'identifiant, deux arguments courts (au plus 21 octets pour l'identifiant, point 75) : « the event {at} of the call is refused: the device {id} no longer exists, or is not an injected device », avec le renvoi à `input.device.list`. Au §9, remplacer « (`commandes.md` §3.13). **Changer le mode » par « (`commandes.md` §3.13). Chaque commande déclare dans son catalogue chacun des codes de refus et d'avertissement de son module que sa ligne nomme ci-dessous, les codes généraux du registre (`command.*`) étant déclarés par le registre : un agent les lit par `command.describe` (amendement 8 point 94). **Changer le mode ». Le manuel, `docs/manual/input.md` (section Injecting input et table des commandes), dit qu'un toucher prend toute position finie, même hors de la fenêtre (point 92), et que la source d'heure de la ligne d'injection d'`input.status` est `command` (point 80) ; voir « Ce que l'auteur change ». **Coût** : aucun pendant le jeu. Le catalogue est construit une fois. **Essai** : `simulate_declares_every_code_it_returns`. Il lit l'entrée du catalogue d'`input.event.simulate` et y trouve chacun des huit codes du module que les essais des points 72 (a), 79 et 82 provoquent (avertissement `input.ring_full` compris). Le refus d'un appareil inconnu porte le rang. Les fautes posées : un code retiré de `errors(...)`, et le rang retiré du refus. **Lot** : `entrees-L1`, corrections du troisième tour. | §9 |
| 95 | **Une seule réponse pour la ligne de la file d'injection** (zone 1, S1 ; **précise** le point 80). **Le défaut** : `open_injection` écrit la capacité de la file dans un compte que plus rien ne lit. `InputShared::producer_status`, public jusqu'à `entrees-L2` (point 76), répond encore faux pour `ProducerKind::Injection` (`pushed` à 0, toutes les places libres). **La règle** : `producer_status` répond pour tout producteur, et pour la file d'injection par ses propres sources (point 80). La fonction qui lit ces sources devient privée. `input.status` n'appelle plus que `producer_status`, et ne choisit que la source d'heure. L'écriture de la capacité et sa phrase de doc sont retirées. **Coût** : une écriture relâchée de moins à l'ouverture de la porte ; un choix de plus par appel de `producer_status`, hors de l'image. La ligne de `producer_status` remplace celle d'`injection_status` dans le bloc du point 16 ; le nom `injection_status` du point 91 (a) devient celui de cette fonction privée. **Essai** : `status_tells_the_injection_queue` lit aussi `producer_status(ProducerKind::Injection)`, qui rend les mêmes comptes que la ligne d'`input.status`. La faute posée : la file lue dans les comptes d'un producteur. **Lot** : `entrees-L1`, corrections du troisième tour. | §4, bloc du point 16, amendement 8 point 80 |
| 96 | **`CheckedInjection` n'a pas de durée de vie** (amendement 1 de l'auteur, confirmé par la zone 2 ; **précise** les points 78 et 84). Depuis que l'entrée vérifiée ne garde que sa case et son enregistrement (zone C, F4 du second tour), elle n'emprunte rien. Une durée de vie y serait inutilisée, et Rust la refuserait. Les lignes de `InjectionPort::check` au §4 et de `write` au bloc du point 16 sont accordées. **Coût** : aucun. **Essai** : aucun neuf ; le compilateur le tient. **Lot** : `entrees-L1` (déjà fait dans le code). | §4, bloc du point 16 |
| 97 | **Les réglages de l'injection et `input.background` ont leurs essais** (zone 2, T1 et T2 ; **précise** les points 79, 82 et 26). (a) `rules_changed_in_operation_take_effect_at_the_service_point` change aussi, par l'hôte, `input.inject.time_window_ms` et `input.inject.max_motion` en marche. Au point de service, l'état des commandes porte les deux valeurs neuves, et un mouvement à l'ancienne borne `max_motion`, abaissée, est refusé `input.value_out_of_range`. Cela ne dépend d'aucune heure. La faute posée : `apply` qui oublie l'une des deux copies. (b) `preparation_reads_the_inject_settings` prépare le module avec deux valeurs de `InputInjectSettings` différentes et non par défaut. L'état installé porte chacune à sa place. La faute posée : `prepare` qui copie `max_motion` dans `time_window_ms`. (c) `background_keep_writes_presses_after_focus_loss` : avec `input.background = keep`, après la perte du focus, le mot des appuis acceptés reste vrai : `set_process_focus(false)` et `accepts_presses()` rendent vrai. Avec `ignore`, ils rendent faux, et repasser de `keep` à `ignore` sans le focus les rend faux de nouveau. L'anneau n'arrête aucun appui : ce sont les producteurs qui lisent ce mot (point 26), et `background_presses_dropped_releases_kept` (point 26), sur le pas que joue aussi `producer_releases_when_focus_falls` (point 55 (b)), prouve qu'un producteur n'écrit pas d'appui quand il est faux. Les fautes posées : `apply` qui n'appelle plus `set_background`, et `set_background` qui n'efface pas son bit en repassant à `ignore` (point 99). **Coût** : aucun, des essais. **Lot** : `entrees-L1`, corrections du troisième tour ; les trois vont au critère de fin d'`entrees-L1` (§14). | §12, §14 (`entrees-L1`) |
| 98 | (conformité des points 92 à 97 : des écarts, aucun bloquant ; l'auteur peut coder la liste de l'étude telle quelle) Ce qu'elle accorde, en place : (a) **la demande du point 93 à `core.md` est écrite au §13.6, demande (7)** : l'hôte des modules garde entière l'erreur d'une préparation refusée et la rend dans ses événements et son état ; sans elle, on ne saurait jamais pourquoi le module des entrées n'a pas démarré ; (b) **les cinq essais neufs ou refaits des points 93, 94 et 97 sont au critère de fin d'`entrees-L1`** ; (c) quand le système refuse un fil, le message garde sa raison courte, en dernier et seul argument, et l'essai joue aussi le cas d'un ordonnanceur qui s'arrête, sans conseil de réglage ; (d) le manuel est nommé là où les points 92 et 94 le changent ; (e) ce qu'un message garde d'un argument est dit juste ; (f) `producer_status` reste publique jusqu'au lot suivant des entrées. Noté : une position de toucher très grande passe désormais ; un lecteur à venir qui la ramènerait sur 32 bits en ferait un infini. Lot : `entrees-L1` | §13.6, §14, points 92 à 97 |
| 99 | **L'essai de `input.background` prouve le mot que lisent les producteurs** (arrêt de l'auteur ; **corrige** le point 97 (c)). **Le constat, vérifié dans le code** : `ProducerRing::front` ne lit pas le mot des appuis acceptés. Ce mot n'est lu que par `accepts_presses`, et rendu par `set_process_focus` et `focus_lost`. Le point 26 met la décision chez chaque producteur, aucune chez l'anneau : avec `ignore`, un appui écrit sur l'anneau rend aussi `Written::Pushed`, et l'essai demandé ne verrait jamais sa faute. **La règle, telle qu'elle doit se lire** : `input.background` ne change que le mot des appuis acceptés. Avec `keep`, le mot reste vrai sans le focus ; avec `ignore`, il suit le focus. Chaque producteur lit ce mot et n'écrit ni appui, ni axe, ni mouvement, ni toucher, ni texte tant qu'il est faux (point 26). **L'essai garde son nom**, `background_keep_writes_presses_after_focus_loss`, nommé au critère de fin depuis le point 98 (b). Il change l'ensemble de base par l'hôte, au point de service, et prouve le mot dans les deux règles et dans les deux sens. Il fait tomber le focus par `set_process_focus(false)` sur l'anneau de la fenêtre, le seul qui écrit le bit du focus (point 44) : sur un autre anneau, cet appel n'écrit rien. Les deux fautes posées font échouer l'essai. L'assertion de `rules_changed_in_operation_take_effect_at_the_service_point` peut rester ; elle n'est plus la seule preuve. **La preuve côté producteur existe dans ce lot** : `producer_releases_when_focus_falls`, du jeu de conformité (point 55 (b)), attend non écrits les appuis, axes et mouvements que le jeu joue tant que le mot est faux ; la faute d'un producteur qui écrit un appui sans le focus est posée par `background_presses_dropped_releases_kept` (point 26), celle d'un producteur qui ne relâche rien par `producer_releases_when_focus_falls`. Tout producteur qui a son fil le joue : gilrs (`entrees-L3`), les entrées brutes (`entrees-L4`) et le kit d'une console. Les producteurs du fil principal ont leur propre suite : la fenêtre par `window_conformance` (`fenetre-L1`, point 55 (d)), GameController par `game_controller_releases_on_focus_loss` (`entrees-L4`, point 86). Rien ne manque. Dans le point 97 (c), remplacer « un appui écrit sur l'anneau de la fenêtre rend `Written::Pushed`. Avec `ignore`, il n'est pas écrit. La faute posée : `apply` qui n'appelle plus `set_background`. » par « le mot des appuis acceptés reste vrai : `set_process_focus(false)` et `accepts_presses()` rendent vrai. Avec `ignore`, ils rendent faux, et repasser de `keep` à `ignore` sans le focus les rend faux de nouveau. L'anneau n'arrête aucun appui : ce sont les producteurs qui lisent ce mot (point 26), et `producer_releases_when_focus_falls` (point 55 (b)) prouve qu'un producteur n'écrit pas d'appui quand il est faux. Les fautes posées : `apply` qui n'appelle plus `set_background`, et `set_background` qui n'efface pas son bit en repassant à `ignore` (point 99). ». **Coût** : aucun, un essai. **Lot** : `entrees-L1`, corrections du troisième tour. | amendement 8 point 97 (c), §14 (`entrees-L1`) |
| 100 | **La source d'heure d'`input.status` se lit à sa seule source** (zone 2 du troisième tour, S1 ; **précise** le point 95). Le retrait que l'auteur a fait (`ee1a1106`) est gardé. `input.status` lit la règle que tiennent les producteurs (`StampRules::uses_system`, une lecture relâchée, hors de l'image), et l'état des commandes n'en garde plus de copie. Une copie tenue d'accord à la main est un second endroit qui peut mentir : la règle de l'écrivain unique, déjà suivie pour le focus et l'heure, le retire. Rien de public ne change. **Coût** : par `input.status`, une lecture relâchée au lieu d'un champ ; au point de service, une écriture simple de moins. **Essai** : `rules_changed_in_operation_take_effect_at_the_service_point`, où la source dit `reception` après le changement. La faute posée : `input.status` qui dit toujours `auto`. **Lot** : `entrees-L1` (déjà fait dans le code). | amendement 8 point 95 |
| 101 | **Une raison de l'ordonnanceur tient dans ce qu'un message garde** (raison longue du point 93 (b), dite par l'auteur). **Le constat** : `t3dd_tasks` rend deux raisons pour `ThreadSpawnFailed`. Celle du système fait 31 octets. Celle du fournisseur sans fil (« the provider gives no thread (zero worker threads) ») en fait 50, plus que les 47 qu'un message garde d'un argument seul. Elle serait coupée à sa fin, avec la marque : la cause reste entière dans le texte fixe du point 93 (b), et seuls les derniers mots de la raison se perdent. C'est ce que le point 98 (c) admet, et c'est **acceptable en attendant**. **Ce que je veux** : aucun message coupé. La correction ne va pas au module des entrées, qui ne choisit pas ces textes : elle va à leur source. Chaque raison statique que `t3dd_tasks` donne dans une erreur, et qu'un appelant met en argument de message, tient en 47 octets. Par exemple, « the provider has no worker thread », 33 octets. Un essai de `t3dd_tasks` vérifie chacune. Le même défaut que le point 93 se trouve dans le refus d'un travail des commandes (`t3dd_tasks/src/job.rs`, `refusal`, qui met le texte entier d'une erreur en argument). Il part dans la même demande. Au §13.6, remplacer « **`ordonnanceur.md`** : rien à ajouter : les fils se déclarent (§3.6). » par « **`ordonnanceur.md`** : les fils se déclarent (§3.6). Une demande (amendement 8 point 101) : chaque raison statique d'une erreur de `t3dd_tasks` qu'un appelant met en argument de message (`ThreadSpawnFailed::reason`) tient en 47 octets, vérifié par un essai de `t3dd_tasks` (celle du fournisseur sans fil en fait 50) ; et le refus d'un travail des commandes (`job.rs`, `refusal`) écrit sa cause dans son texte fixe, selon la variante, au lieu de mettre le texte de l'erreur en argument, la règle du point 93. ». Dans le point 93, remplacer « `ThreadSpawnFailed` et `Stopping` donnent chacun leur message, sans conseil de réglage. Aucun argument n'est coupé : la marque de coupure du message est fausse. » par « `ThreadSpawnFailed`, avec la raison du système, et `Stopping` donnent chacun leur message, sans conseil de réglage. Aucun argument n'est coupé : la marque de coupure du message est fausse (la raison de 50 octets du fournisseur sans fil attend la demande du point 101 à `ordonnanceur.md`). ». **Coût** : aucun ; des textes fixes. **Essai** : `a_refusal_of_the_preparation_keeps_the_text_of_its_cause`, tel que l'auteur l'a refait (la raison du système). Dans `t3dd_tasks`, au lot qui prend la demande, un essai qui vérifie chaque raison statique. **Lot** : `entrees-L1`, rien de plus ; la demande va au prochain lot d'`ordonnanceur.md`. | §13.6, amendement 8 point 93 |
| 102 | (conformité des points 99 à 101 : deux écarts mineurs, aucun bloquant ; rien ne change pour l'essai du point 99, juste sur le code) Ce qu'elle accorde, en place : (a) l'essai qui prouve qu'un producteur n'écrit pas d'appui sans le focus est `background_presses_dropped_releases_kept`, déjà nommé au point 26 ; `producer_releases_when_focus_falls` ne prouve que le relâché ; (b) dans l'essai du point 99, le focus tombe sur l'anneau de la fenêtre, le seul dont `set_process_focus` écrit le mot : sur un autre anneau, l'appel ne fait que rendre l'état. Noté : aucun essai ne pose la faute d'un axe ou d'un mouvement écrit sans le focus (hors de ces points). Lot : `entrees-L1` | points 97 (c) et 99 |

**Bloc du point 16 de l'amendement 8** (§4, `t3dd_input`, en entier pour ce qui change) :

```rust
// --- t3dd_input (module `input`) --- amendment 8: these lines replace their namesakes of §4
pub const BUTTON_CODES: u16 = 512;      // Fixed (format): the codes of the buttons, common to every kind of device
pub const AXIS_CODES: u16 = 16;         // Fixed (format): the codes of the absolute axes
pub const TEXT_PIECE_BYTES: usize = 35; // Fixed (format): the bytes of text one record carries
#[repr(C, align(64))]
pub struct InputRecord { pub at_ns: u64, pub(crate) seq: u32, pub device: u32, pub window: u32, pub kind: InputKind, pub flags: RecordFlags,
                         pub code: u16, pub payload: [u8; 36], _reserved: u32 }             // 64 bytes: a format; payload by kind (§3.9)
impl InputRecord { pub fn text(&self) -> Option<&str>; }                                     // a piece of text, read in the payload
impl RecordFlags { pub const TEXT_CONTINUES: RecordFlags; }   // bit 5: every piece of a text but its last
pub enum ProducerKind { Window, GameController, Pads, Raw, Injection, Platform(u8) }       // numbers 0 to 4, then 5 + n, n below the makers the host gives (ProducerKind::platform(n) -> Option<ProducerKind>): the order of equal times
pub enum InputPath { WindowEvents, RawInput, Gilrs, XInput, GameInput, GameController, Injection, Platform }   // GameInput: amendment 12
pub enum Written { Pushed, Overflowed, StaleDevice, UnknownCode, TouchPointsFull, UnknownFinger }        // every refusal counted per producer
pub struct Released { pub released: u32, pub overflowed: u32, pub accepts_presses: bool }
pub struct ProducerRing { /* SpscRing<InputRecord> of core.md, one writer; its attached slots, its finger places, the time of its last record */ }
impl ProducerRing {
    pub fn served_natively(&self, kind: InputKind) -> bool;                                 // one atomic load
    pub fn attach(&mut self, kind: DeviceKind, path: InputPath, name: NameId, window: u32, time: EventTime) -> Result<InputDeviceId, DeviceRefusal>;
    pub fn front(&mut self, device: InputDeviceId, window: u32, kind: InputKind, code: u16, down: bool, time: EventTime) -> Written;
    pub fn key_repeat(&mut self, device: InputDeviceId, window: u32, code: u16, time: EventTime) -> Written;
    pub fn axis(&mut self, device: InputDeviceId, window: u32, axis: u16, value: f32, time: EventTime) -> Written;
    pub fn motion(&mut self, device: InputDeviceId, window: u32, kind: InputKind, delta: [f64; 2], time: EventTime) -> Written;
    pub fn touch(&mut self, device: InputDeviceId, window: u32, finger: u64, phase: TouchPhase, position: [f64; 2],
                 pressure: Option<f32>, time: EventTime) -> Written;                         // finger: the system's id, given a place
    pub fn text(&mut self, device: InputDeviceId, window: u32, text: &str, time: EventTime) -> Written;   // in pieces; whole or counted
    pub fn detach(&mut self, device: InputDeviceId, button_kind: InputKind, time: EventTime) -> Written;
    pub fn focus_lost(&mut self, window: u32, time: EventTime) -> Released;               // never writes the focus word, returns it; releases, rests the axes and cancels the fingers of this ring unless input.focus_loss.release is false
    pub fn set_process_focus(&mut self, focused: bool) -> bool;   // ring of Window only, main thread: the one writer of the focus bit; returns whether presses are accepted
    pub fn accepts_presses(&self) -> bool;   // one relaxed load; for a producer off the main thread (gilrs, a kit)
}
pub trait InputProducer: Send { fn run(&mut self, out: &mut ProducerRing, stop: &DedicatedContext); }   // gilrs, raw input, a console kit; its ring lent for this life (§3.20)
pub trait InputProducerMaker: Send + Sync { fn make(&self) -> Box<dyn InputProducer>; fn path_name(&self) -> &'static str; }   // cold; given by the host
/// XInput on Windows (rusty-xinput): made and used on t3dd-input-raw only, never shared; its one reader.
pub trait PadPoller { fn poll(&mut self, out: &mut ProducerRing, now: Nanos) -> PollReport; }   // never waits on anything but the system call
// --- t3dd_input: the module, a kit's producers, the codes of refusal (amendment 8 point 73) ---
pub struct InputModule { /* private: the makers of a console kit's producers */ }
impl InputModule { pub const fn new(platform: &'static [&'static dyn InputProducerMaker]) -> Self; }   // a console host makes its own static module
impl t3dd_module::ModuleDefinition for InputModule {}
pub static MODULE: InputModule;   // InputModule::new(&[]): the module a game's generated list names
pub const WINDOW_RING: &str = "window_ring";   // the offer the module window takes
impl ProducerKind { pub const fn platform(n: usize) -> Option<ProducerKind>; }   // None from n = 251 on: the number 5 + n fits a byte
// pub mod codes: the codes of refusal, one declaration each, and ALL
t3dd_base::error_code!(pub RING_FULL = "input.ring_full");
t3dd_base::error_code!(pub UNKNOWN_CODE = "input.unknown_code");
t3dd_base::error_code!(pub DEVICE_TABLE_FULL = "input.device_table_full");
t3dd_base::error_code!(pub UNKNOWN_DEVICE = "input.unknown_device");
t3dd_base::error_code!(pub KIND_NOT_INJECTABLE = "input.kind_not_injectable");
t3dd_base::error_code!(pub MISSING_ARGUMENT = "input.missing_argument");
t3dd_base::error_code!(pub TEXT_TOO_LONG = "input.text_too_long");
t3dd_base::error_code!(pub TOO_MANY_PLATFORM_PRODUCERS = "input.too_many_platform_producers");
t3dd_base::error_code!(pub TIME_OUT_OF_RANGE = "input.time_out_of_range");
t3dd_base::error_code!(pub VALUE_OUT_OF_RANGE = "input.value_out_of_range");
pub static ALL: &[&ErrorCode];   // the ten above, declared by the module (amendment 8, point 79 and point 82)
// --- t3dd_input, internal to the crate (amendment 8, points 79 to 84) ---
pub(crate) const INJECT_MAX_EVENTS_MOST: u32 = 65_536;   // Setting bound (input.inject.max_events): its declared top, read by its range and by TEXT_ARG_MAX_BYTES
pub(crate) const TEXT_ARG_MAX_BYTES: u32;                 // INJECT_MAX_EVENTS_MOST × TEXT_PIECE_BYTES (2 293 760), computed and checked at compile time: no call carries a longer text
pub(crate) const AXIS_VALUE_MOST: f64 = 1.0;              // Fixed (format): an absolute axis on the board lies within −1 to 1, the range of the common path (gilrs)
pub struct InputInjectSettings { pub max_events: u32, pub devices: u16, pub time_window_ms: u32, pub max_motion: u32 }   // two settings more, read at the next service point
impl InputShared { pub fn producer_status(&self, kind: ProducerKind) -> ProducerStatus; }   // off the frame; for the injection queue, its own sources: the door open, capacity − len, accepted, not taken for a full queue, times raised (amendment 8, points 80 and 95); public until entrees-L2, like InputShared (point 76)
pub(crate) struct InjectionCall<'a> { /* the door, the next number of the call, the last one reserved */ }
impl InjectionCall<'_> {
    pub(crate) fn write(&mut self, checked: &CheckedInjection, queued: impl FnOnce()) -> Result<InjectionId, QueueFull>;   // queue, accepted + 1, slot; only a full queue stops it
    pub(crate) fn not_injected(self, events: usize);   // the queue full: one relaxed add to the overflows of the injection, then the end of the call
}
impl Drop for InjectionCall<'_> { fn drop(&mut self); }   // in flight − 1, whatever way the call ends
```

**Ce que paie chaque chemin touché par l'amendement 8** (aucun chiffre mesuré) :

| Chemin | Avant | Après |
|--------|-------|-------|
| écrire un événement (fil du producteur) | §3.9 et le rapport de l'auteur | plus une comparaison et une écriture locale (l'heure qui ne recule pas, point 4) ; un toucher : au plus `input.touch.max_points` comparaisons locales (point 6) ; un texte : moins qu'avant, sans anneau d'octets (point 5) |
| frontière, sans injection | une tentative sur la file, un regard par anneau | un regard par anneau, et une lecture en acquisition de `injections_accepted`, comparée au compte de la frontière : aucun `pop`, aucune barrière `SeqCst` (point 81) |
| frontière, par enregistrement injecté | la remise | plus une comparaison (point 4 b) ; un `pop` par enregistrement compté, jamais un `pop` qui trouve la file vide (point 81) ; à un pas qui a pris une injection, deux lectures et la comparaison des cases injectées (point 8), et au plus une écriture relâchée du compte des heures relevées (point 80) |
| injecter (fil d'une commande, hors de l'image) | vérification, compteur, file, case | par appel, deux opérations atomiques sur `injections_in_flight` et une sur les numéros (point 84) ; par injection, une sur `injections_accepted` (point 8) ; par événement, une comparaison de l'heure donnée et au plus deux de la valeur (points 79, 82) ; deux lectures pour l'appareil nommé (point 10) ; à la file pleine, une addition atomique par appel (point 80) |
| perte du focus | rien d'écrit | à l'avis seulement : les cases de l'anneau, un « et » et une écriture par bouton tenu (point 1) |
| démarrage ou fin d'un fil de producteur | ouvrir un anneau | deux opérations de la file d'une place (point 13) |

Aucune allocation, aucun verrou et aucune attente ne s'ajoutent sur aucun de ces chemins. Aucun chiffre n'est mesuré : B6 et `bench/latence` les chiffreront.

**Lignes de lot du §14 : ce que l'amendement 8 y change** (l'agent qui conduit accorde le tableau du §14 à la fusion de chaque lot ; d'ici là ceci fait foi) :

**`entrees-L1`**
- *Contenu*, en entier : module `input` (déclaration, `prepare`, `install`, `stop`) ; `InputRecord` (charge par genre, texte en morceaux, `BUTTON_CODES`, `AXIS_CODES`) ; anneaux par producteur (heure qui ne recule jamais, places des doigts, cases branchées, `focus_lost`, `served_natively`) ; file d'injection (`input.inject.devices` appareils injectés, toucher et texte injectés, correction des cases injectées à la frontière) ; `InputStateBoard` (sommes à `MOTION_SUM_SCALE`, lectures bornées, case d'un appareil injecté par opérations à plusieurs écrivains) ; table des appareils et leur cycle de vie ; injection par commande ; `InputProducer` (sur `&DedicatedContext`, son anneau prêté à chaque vie du fil) ; `InputProducerMaker` et les places `Platform(n)` du kit d'une console ; jeu d'essais de conformité des producteurs ; les cinq commandes `input.status`, `input.device.list`, `input.device.get`, `input.state.get`, `input.event.simulate`, sans ce qu'elles lisent d'autres lots (point 64) ; amendement 8 points 1 à 15.
- *Fichiers possédés* : ceux du §14, plus `crates/t3dd_input/src/{test_support,module/tests,inject/tests,producer/tests}.rs`, `docs/manual/input.md` et sa ligne de `docs/manual/README.md` (point 68).
- *Critère de fin*, en entier : `input_off_costs_nothing` (sans gilrs), `device_slot_reused_with_new_generation`, `ring_overflow_resyncs_held_buttons`, `stamp_rejected_on_skew`, `board_read_is_bounded`, `input_path_allocates_nothing`, `input_conformance`, `focus_loss_releases_every_held_button`, `producer_time_never_goes_back`, `text_cut_in_pieces_at_char_boundaries`, `touch_fingers_bounded_and_counted`, `concurrent_injections_agree_within_one_step`, `injected_touch_and_text_take_the_real_path`, `unknown_device_refused_by_name`, `ring_lent_to_each_life_of_its_thread`, `platform_producer_plugs_in_without_engine_change` ; aux corrections du second tour (points 79 à 86) : `injected_time_outside_the_window_is_refused`, `status_tells_the_injection_queue`, `uncounted_injection_waits_for_its_count`, `injected_values_are_bounded`, `text_argument_bound_reads_its_two_bounds`, `one_flight_per_call_defers_the_correction`, `conformance_refuses_main_thread_producers` ; aux corrections du troisième tour (points 93, 94 et 97) : `a_refusal_of_the_preparation_keeps_the_text_of_its_cause`, `simulate_declares_every_code_it_returns`, `rules_changed_in_operation_take_effect_at_the_service_point`, `preparation_reads_the_inject_settings`, `background_keep_writes_presses_after_focus_loss` ; au troisième temps, après `modules-garde` (point 65) : `ring_overflow_reported_once_per_interval`, `device_events_follow_attach_and_detach` ; `tools/check.sh`.

**`fenetre-L1`**
- *Contenu* : « perte du focus » devient « perte du focus par `ProducerRing::focus_lost` (amendement 8 point 1), les touches synthétiques de winit ignorées (point 2) ».
- *Dépend de*, en entier : `entrees-L1`, dès son premier temps et ses retouches (amendement 8 points 1 à 7, 9, 15 : l'interface de `ProducerRing` qu'il appelle ; DEC-258, amendement 3) ; l'anneau du producteur `Window`, remis par le module `input` au module `window` (`core.md` amendement 25 points 131 et 132 ; amendement 7 point 1 de ce design) ; l'amendement « remise du fil principal » de `core.md`, **codé** dans la façade (§13.6).
- *Critère de fin* : ajouter `winit_synthetic_keys_are_ignored`.

**`entrees-L2`**
- *Contenu*, ajouter à la fin : « ; le texte lu dans la charge (`InputRecord::text`, amendement 8 point 5) ; les codes de la table des éléments sous `BUTTON_CODES` et `AXIS_CODES` (point 9) ; les deux sources de `two_local_players_two_sources` sont deux appareils injectés (`input.inject.devices`, point 10) ».
- *Critère de fin* : ajouter `element_codes_fit_the_board`.

**`entrees-L3`**
- *Contenu*, ajouter : « ; le producteur de gilrs fait par son `InputProducerMaker` à chaque vie du fil, son anneau prêté à chaque vie (amendement 8 point 13) ; `run` reçoit `&DedicatedContext` (point 3) ».

**`entrees-L4`**
- *Contenu*, ajouter : « ; la bascule d'un genre écrit ses relâchés par la remise à zéro de `focus_lost`, interne à la crate et sans condition (amendement 8 point 1) ; l'écrivain de GameController, sur le fil principal, appelle `focus_lost` à la perte du focus ; `PadPoller::poll` sans le tableau (point 16) ».
- *Critère de fin* : ajouter `game_controller_releases_on_focus_loss` (point 86) ; les axes de XInput et de GameController ramenés dans −1 à 1 avant leur anneau (point 82 (a)).

**Amendement 9 (2026-11-30, écrit par l'architecte en brouillon ; sa validation revient à l'agent qui conduit, DEC-233 et DEC-263)** : ce que la réponse du mainteneur au contrôle des specs (DEC-263) et ce contrôle lui-même font écrire à ce design. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (**remplacé par DEC-268 et l'amendement 12** : GameInput sert les manettes sous Windows dès P2, le lot `entrees-gameinput` passe en P2, et la ligne du §13.1 ne vaut plus que pour le repli, quand GameInput manque ; ce qui suit est l'histoire) (**étendue corrigée par l'amendement 10** : la ligne du §13.1 disait alors toutes les conséquences, plus larges que « 8 ms » et « compté ») (DEC-263 ; **remplace** la ligne « EX-14 sous XInput » du §13.1, accordée en place) **Les manettes sous Windows : un écart déclaré, daté, à un seul endroit.** La ligne « Écart déclaré DEC-263 » du §13.1 dit en clair les deux conséquences gardées par le mainteneur : jusqu'à 8 ms d'âge de plus pour une manette (contre EX-11) et un appui très bref d'une manette XInput perdu pour le jeu, seulement compté (contre EX-14) ; ce qui les montre (`input.status`, `input.pad_change_unseen`, B6) ; et ce qui les ferme : le lot **`entrees-gameinput`**, dans le premier chantier après P2 qui a une machine Windows de mesure et la licence de GameInput lue (condition de DEC-251), après une question neuve au mainteneur. Les passages qui en parlent la citent, sans la répéter : §2 (lignes `EX-11` et `EX-14`, accordées en place), §3.9 (la lecture de XInput, accordée en place), §3.10 (« L'âge à l'usage, borné », une phrase ajoutée en place) | §2, §3.9, §3.10, §13.1 |
| 2 | (contrôle des specs, troisième point de ce design ; **remplace** la ligne « l'exemple du brief de P2 » du §13.1 et la phrase « Écart au brief en P2 » du §14, accordées en place) **L'exemple entier est un critère de la porte de P2.** Le brief de P2 demande `examples/p2-fenetre` : « une fenêtre, un rendu bindless minimal, une caméra à late latching ». Le design laissait l'exemple s'arrêter à `exemple-L2` si les premiers lots de `render-graph.md` et de `shaders-et-pipelines.md` n'étaient pas fusionnés à la porte : un choix d'agent qu'aucune décision ne couvre. Rien ne l'empêche vraiment : ces deux designs font partie des quatre du brief de P2, leurs premiers lots appartiennent donc au chantier. **La porte de P2 attend `exemple-L3`** ; un retard de ces lots retarde la porte, il ne retire rien du critère. Aucune question au mainteneur. **Ligne de `docs/plan/P2-lots.md` à compléter par l'agent qui conduit** : `exemple-L3` est un critère de fin du chantier, et son critère de fin nomme le rendu bindless minimal (une passe qui lit le bloc de la caméra par son adresse) et la caméra relue juste avant la soumission | §13.1, §14 |

**Amendement 10 (2026-11-30, écrit par l'architecte en brouillon ; sa validation revient à l'agent qui conduit, DEC-233)** : ce que la conformité de l'amendement 9 (avec `frame.md` 22, `gpu.md` 11, `workspace.md` 31 ; non conforme : 4 bloquants, 9 majeurs, 7 mineurs) fait accorder à ce design ; avec `frame.md` amendement 22, repris le même jour. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (M1, juste ; **remplace**, accordés en place, au §3.12 « Ce qui compte comme quelque chose de neuf à montrer » la phrase « Une image est due quand un pas neuf est publié, ou… », la puce « l'éditeur ne passe pas par là », au même endroit « l'éditeur redessine à la demande », le commentaire d'`image_due` au §4, et la ligne `present.status` du §9) **Le dessin à la demande, défaut de tout hôte, suit `frame.md` amendement 22.** Ce qui est neuf se décide **au conducteur, à un seul endroit** (le critère de `conductor/cycle.rs`, complété) ; `PresentStage::image_due` rend une demande à **chaque** rafraîchissement que l'écran et la borne des images en vol permettent, **tant que son signal tourne** (le repos de l'étage, qui arrête le signal, est l'amendement 11), sans juger la nouveauté : un jeu à 120 pas par seconde sur un écran à 240 Hz dessine à 240 (avec l'ancien modèle, « un pas neuf ou une demande », une image sur deux n'aurait pas été due). La présentation demande une image (`ImageRequestHandle::request`) à chaque changement de cadence, d'espace de couleur, de réserve de luminosité HDR, et de réglage de sortie. `present.status` dit par étage la raison de la dernière image, depuis quand il est au repos, et qui tient `OutputActivity`. Lot : `presentation-L2` (sa ligne du §14 est complétée en place, avec ses essais du dessin à la demande ; leur liste finale, partagée avec `frame-sortie-au-repos`, est celle de l'amendement 11) | §3.12, §4, §9, §14 |
| 2 | (M7, juste ; accordé en place) La ligne `exemple-L3` du §14 disait encore « s'il ne part pas avant la porte de P2, l'écart est dit (§13.1) » : elle dit maintenant **critère de la porte de P2** (amendement 9 point 2) | §14 |
| 3 | (B3 et M9, justes ; **remplace** la ligne de l'écart déclaré DEC-263 du §13.1, la ligne `EX-14` du §2, la phrase du §3.9 sur XInput et celle du §3.10, accordées en place) **Les conséquences exactes et complètes de « pas de GameInput en P2 »**, plus larges que ce que DEC-263 avait accepté (« une manette XInput », « jusqu'à 8 ms », « compté ») : (1) l'âge : XInput en jeu, + `input.pad.read_lead_us` ; **XInput au repos, jusqu'à `input.pad.rest_poll_ms`, 16 ms par défaut** (1 à 1 000) pour le premier appui ; une manette lue par gilrs, + 8 ms ; (2) l'appui bref : XInput, perdu et compté sous l'intervalle de lecture ; **gilrs, perdu sous 8 ms, sans compte** (confirmé depuis par la lecture du source de `gilrs-core` 0.6.8, GI10) ; (3) **toutes les manettes passent à gilrs**, XInput comprises, dès qu'une manette que XInput ne voit pas est branchée, ou quand la lecture XInput est plus vieille que gilrs : elles perdent alors aussi leurs appuis brefs, sans compte. Ces conséquences ont été posées au mainteneur par questionnaire, avec quatre options (la question est écrite à l'amendement 11 point 3 ; la recommandée était la lecture des manettes HID par les entrées brutes). **Tranché le 2026-11-30 (14 h 28) : « GameInput dès P2 » (DEC-268)**, l'option (4), qui remplace DEC-251 pour GameInput et DEC-263. **La conséquence est l'amendement 12** : GameInput sert les manettes sous Windows dès P2 (lot `entrees-gameinput`), XInput et gilrs deviennent le repli quand GameInput manque, et ces trois conséquences ne valent plus que dans ce repli, à la ligne du §13.1 | §2, §3.9, §3.10, §13.1 ; amendement 12 |
| 4 | **Ce que la conformité a trouvé pour ce design, et ce qui a changé** : B3 (l'écart déborde de DEC-263) et M9 (« 8 ms » faux au repos) : point 3 ; M1 (ancien modèle de dessin) : point 1 ; M7 (`exemple-L3` au §14) : point 2. **Écarté** : rien | — |

**Amendement 11 (2026-11-30, écrit par l'architecte en brouillon ; sa validation revient à l'agent qui conduit, DEC-233)** : ce que la seconde conformité des amendements 9 et 10 (avec `frame.md` 22, `gpu.md` 11, `workspace.md` 31 ; sur `2150fc9c`, non conforme : 1 bloquant, 4 majeurs, 4 mineurs) fait écrire à ce design ; avec `frame.md` amendement 22 points 10 et 11. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (N1, bloquant, juste : le texte neuf faisait rendre une image due à chaque rafraîchissement, et le texte resté mettait le lien en pause « quand aucune image n'est due » sans que rien ne le reprenne pour un neuf qui n'est pas une demande ; **remplace**, accordés en place, au §3.6 la règle « ce qui se règle, et quand » (pause et reprise), au §3.12 la phrase du départ « et qu'il y a quelque chose de neuf à montrer », le paragraphe « Ce qui compte comme quelque chose de neuf », la dernière phrase du point 3 de la route des demandes, le paragraphe « Quand rien ne change », au §4 le commentaire d'`image_due`, au §6 la ligne « fil de présentation » des réveils au repos, au §9 la ligne `present.status`, et l'amendement 10 point 1) **Le repos de l'étage : un protocole entier, écrit au §3.12** (« Le repos de l'étage : qui l'y met, qui l'en sort, par quel signal »). Le conducteur seul juge le neuf et décide : `rest(true)` au premier refus faute de neuf, `rest(false)` au premier neuf vu, quel qu'il soit (un pas publié, une entrée, une demande, une activité) ; tout neuf passe par lui (`frame.md` amendement 22 point 10 (a)). `PresentStage` écrit un **mot d'état** de la sortie (au repos ou non, l'heure datée la plus proche ; la dernière écriture gagne) et réveille son fil ; le fil en tire l'état du signal (`running`, `dated`, `paused`) ; sous Apple, le fil principal pose la pause du lien d'après **l'état le plus récent**, jamais une suite de bascules. Aucun réveil perdu (un neuf pendant que la pause se pose la défait), aucun coût au repos. Signatures au §4 : `rest`, `system_image_requested_at`, `OutputStateWord` | §3.6, §3.12, §4, §6, §9, amendement 10 point 1 |
| 2 | (N3, juste ; avec `frame.md` amendement 22 point 10 (c)) **L'image d'une heure donnée** (une vidéo) : servie au premier rafraîchissement dont l'heure visée V vérifie V ≥ l'heure demandée − une demi-période ; l'étage reste au repos, le signal en `dated` : le fil seul se réveille à chaque rafraîchissement, le conducteur seulement aux images dues ; l'essai vérifie les heures (`video_frames_shown_at_their_display_time`) | §3.12, §4, §6 |
| 3 | (N5, juste) **La question des manettes, complète, et sa réponse.** La question posée au mainteneur : « Sous Windows, tant que GameInput n'est pas pris, les manettes ont des défauts plus larges que ceux acceptés le 30 novembre (au repos, jusqu'à 16 ms avant le premier appui sur une manette Xbox ; un appui de moins de 8 ms perdu sans compte sur une manette d'une autre marque ; et, dès qu'une telle manette est branchée, toutes passent par ce chemin) : que fait-on en P2 ? » ; quatre options, avec leur coût : (1) recommandée par l'architecte, lire les manettes des autres marques par les entrées brutes de Windows, XInput gardé pour les manettes Xbox ; (2) XInput pour les manettes Xbox, gilrs pour les autres ; (3) accepter l'écart pour P2 ; (4) GameInput dès P2 (sa licence à lire, un fichier à livrer avec chaque jeu, rien de mesurable sans machine Windows). Baisser `input.pad.rest_poll_ms` n'était pas proposé (des réveils au repos en plus, contre C-5, pour la seule première attente d'une manette Xbox). **Réponse du mainteneur, le 2026-11-30 (14 h 28) : (4), « GameInput dès P2 » (DEC-268)**, qui remplace DEC-251 pour GameInput et DEC-263. **Sa conséquence est écrite par l'amendement 12** ; ce qu'il en reste ouvert, la licence du moteur d'exécution et les téléchargements, est posé aux questions 9 et 10 du §13.4, comme DEC-268 le demande | amendement 10 point 3, §13.1, §13.4 ; amendement 12 |
| 4 | (avec `frame.md` amendement 22 point 10 (d)) **Le lot `presentation-L2` ne touche plus au conducteur** : la part de `t3dd_frame` (`OutputActivity`, le critère du neuf, `rest`, `request_at`, la page du manuel sur l'obligation des auteurs de modules) part au lot neuf `frame-sortie-au-repos`, que `presentation-L2` attend ; il garde la fenêtre : `src/rest.rs` (neuf, le mot d'état), les trois états du signal sur chaque source, la pause du lien. Ses essais : `on_demand_output_draws_nothing_at_rest`, `background_rate_applies_per_output`, `moving_game_draws_every_refresh`, `paused_free_camera_keeps_drawing`, `output_activity_wakes_a_sleeping_window`, `background_delivery_requests_one_image`, `video_frames_shown_at_their_display_time` (remplace `video_frames_request_not_activity`), `display_change_requests_one_image`, `input_wakes_output_once`, `first_image_after_rest_within_one_period`, `continuous_draws_at_rest`, `rest_pauses_the_signal_and_news_resumes_it` et `rest_race_loses_no_news` (neufs) ; `slow_steps_keep_drawing_until_caught_up` et `output_activity_wakes_a_sleeping_stage` passent au lot du conducteur | §14 |
| 5 | **Ce que la seconde conformité a trouvé pour ce design** : N1 (juste) : point 1 ; N3 (juste) : point 2 ; N5 (juste) : point 3 ; N2 et N4 sont à `frame.md` (amendement 22 points 3, 10 et 11), et ce design n'en reprend que les noms (`changed_step` à la place de `awake` dans `present.status`, la table des places lue de `frame.output.activity.list`). **Écarté, avec la raison** : laisser l'étage juger lui-même le neuf pour décider de la pause (deux juges du neuf, et un étage qui ne voit pas les pas publiés) ; une file des bascules de pause vers le fil principal (une pause et une reprise croisées s'y appliqueraient dans le désordre ; l'état le plus récent suffit et ne grandit pas) ; tenir le lien en pause pendant une vidéo et le reprendre avant chaque image (le délai de reprise n'est pas mesuré, `frame.md` amendement 22 point 4) | — |

**Amendement 12 (2026-11-30 ; la décision est celle du mainteneur, DEC-268 ; texte validé par DEC-233 après sa conformité, sauf le point 30 et la ligne DEC-101 du §13.1, qui attendent la réponse du mainteneur à la question 11 ; les questions 9 et 10 du §13.4 reviennent au mainteneur avant tout code du lot)** : **GameInput dès P2 pour les manettes sous Windows.** Le mainteneur a répondu le 2026-11-30 à la question des amendements 10 et 11 par l'option (4) (DEC-268, qui remplace DEC-251 pour GameInput et DEC-263). Ce design en écrit la conséquence, en place, section par section ; aucune promesse n'est retirée (DEC-264) : le chemin XInput et gilrs reste écrit en entier, comme repli ; le retour de force reste en P7 pour toutes les plateformes ; le clavier et la souris ne changent pas. Sources lues le 2026-11-30 : GI1 à GI11 (§3.2). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Le chemin GameInput** : chargé à l'allumage d'`input` sur `t3dd-input-raw` (le moteur d'exécution le plus récent de Windows, du redistribuable installé ou de la copie livrée à côté du jeu, chacun par son chemin complet ; l'API v4) ; **répartition à la main** : les rappels de GameInput tombent sur ce fil, qui attend la poignée du répartiteur avec ses messages, **sans délai : aucun réveil sans lecture ni avis d'appareil** ; chaque lecture parcourue dans l'historique d'une demi-seconde, datée par le système (paire d'horloges à chaque réveil), en fronts et en axes : **aucun appui perdu** (une lecture sortie de l'historique se compte et resynchronise) ; arrivée et départ par le rappel d'appareils ; boutons par position ; vibrations écrites (FW9), codées en P7 ; aucune allocation de notre code en régime, aucun verrou sur le chemin d'une image, rien chargé sans manettes (`off`) ni module | §1, §2 (EX-11, EX-14), §3.1, §3.2 (GI1 à GI11, « ce qui en découle »), §3.5 (`[gamepad]`), §3.6, §3.9, §3.10, §3.12, §3.13, §3.20, §4, §5 |
| 2 | **Le repli** : XInput et gilrs tels qu'ils étaient écrits, seulement quand GameInput manque ou refuse l'API v4, et si `input.gamepad.fallback = allow` (défaut) ; sinon les manettes bloquées, dites ; **l'écart du §13.1 ne vaut plus que pour ce repli**, redit avec ses chiffres (16 ms au repos pour une manette XInput, + `input.pad.read_lead_us` en jeu ; 8 ms et un appui bref perdu sans compte par gilrs, confirmé par le source, GI10 ; toutes les manettes à gilrs dès qu'une manette que XInput ne voit pas est branchée) ; **le jeu sait quel chemin sert** : `input.gamepad.status`, `input.gamepad.path_changed`, `input.device.list` | §3.5, §3.9, §3.10, §9, §13.1 |
| 3 | **Surface de commande** : la commande `input.gamepad.status` ; les événements `input.gamepad.path_changed` et `input.pad_history_lost` ; `input.gamepad.path` gagne la valeur `xinput` (le repli forcé) et précise `native` (le chemin natif seul) ; quatre réglages neufs, avec défaut, raison et bornes : `input.gamepad.fallback` (`allow`), `input.gameinput.runtime_source` (`auto`), `input.gameinput.dispatch_quota_us` (500), `input.gameinput.wake_threshold_permille` (0, **devenu `auto`, au plancher, par le point 14**) ; **deux de plus après la troisième conformité** : `input.gameinput.stuck_handle_wakes` (64, point 11) et `input.gamepad.axis_change_floor_permille` (4 ‰, point 14), soit **six** ; deux constantes (la version v4 de l'API ; l'historique et les rappels de la bibliothèque) ; les réglages du repli disent qu'ils ne servent que là | §9 |
| 4 | **La frontière** : GameInput va dans `t3dd_win32_bridge` (sa poignée ne sort pas d'une frontière vers une autre) ; la recherche d'une voie sans `unsafe` (aucune crate, rien dans `windows` 0.62.2, ni gilrs, ni Windows.Gaming.Input, ni SDL3, ni le chargeur lié) ; FW7, FW8 neuves, FW9 écrite pour P7, FW2 attend une source de plus (`LoopSource`, scellée) ; invariants 1, 3, 4, 6 complétés ; trois entrelacements et deux classes neufs ; 17 préconditions (PW29 à PW45), dont 7 non vérifiées, chacune refusée d'ici sa lecture ; les comptes : 18 fonctions, 67 préconditions | §10 et son annexe |
| 5 | **Dépendances, licences, téléchargements** : aucune crate neuve (`windows` 0.62.2, `windows-core` 0.62.2, `windows-interface` 0.59.3 sont dans `Cargo.lock` ; deux options de `windows` de plus) ; le moteur d'exécution de GameInput sous licence de Microsoft, hors de la liste blanche : **question 9** ; le paquet NuGet 4.1.315, la CI de Windows et la bibliothèque standard des cibles Windows sur le Mac : **question 10** ; l'en-tête (MIT) lu, jamais compilé ni livré | §8 (`T-NON-51`, état de l'art), §10, §13.4 |
| 6 | **Mémoire, réveils, défauts, alternatives, essais** : la table des manettes réservée ; la ligne des réveils au repos de GameInput (aucun de notre fait ; ceux d'une manette immobile, à relever) ; le repli marqué comme tel dans chaque ligne ; D4 ; huit alternatives rejetées ; les essais d'`entrees-gameinput` et de la frontière, B6, C-2 et C-5 complétés | §6, §7, §11, §12 |
| 7 | **Le lot `entrees-gameinput`, en P2** : ses fichiers, dans la frontière (`src/gameinput/**`) et dans `t3dd_input` (`native/{gameinput,pad_path,gameinput_test_source}.rs`, ses réglages, sa commande, la page du manuel), sans chevaucher un autre lot ; `win32-pont-L1` ne possède plus `src/gameinput/**` et écrit `LoopSource` ; `entrees-L4` l'attend et lui branche la session ; `entrees-L3` ne sert sous Windows qu'en repli ; 25 lots | §14 |
| 8 | **Ce qui n'est pas mesuré** : tout le chemin de Windows est conçu sans être mesuré (la machine de mesure est un Mac, DEC-148) ; sur le Mac, `tools/check.sh` compile et essaie la part sûre sur la source d'essai ; **la frontière n'est compilée et essayée que par la CI de Windows**, tant que la bibliothèque standard des cibles Windows n'est pas sur la machine (question 10 ; rien n'est installé par ce design) ; les mesures attendues d'une machine Windows : B6, C-5, C-2 et C-7 par modèle de manette | §12, §13.1, §13.2, §13.3 |
| 9 | **Ce que l'amendement demande hors de ce design** (portés par l'agent qui conduit) : la valeur `GameInput` d'`InputPath` à écrire par `entrees-L1`, pas encore fusionné, dont le fichier porte l'énumération (l'esquisse de l'amendement 8 est accordée en place) ; la ligne d'`entrees-gameinput` dans `docs/plan/P2-lots.md` ; à l'inscription de `t3dd_win32_bridge` dans `tools/frontieres-autorisees.txt`, GameInput nommé parmi ce qu'elle enveloppe ; au design de l'export de P8, la livraison des deux fichiers selon la question 9 (§13.6) | §4, §13.6, §14 |
| 10 | **Les amendements 9 (point 1), 10 (point 3) et 11 (point 3)**, qui écrivaient la question, disent maintenant la décision et renvoient ici ; la réponse 4 de DEC-251 (§13.4, amendement 1 ligne 4) dit qu'elle est remplacée pour GameInput | §13.4, §15 |
| 11 | (**2026-11-30, troisième conformité, M1** ; **remplace** « `Dispatch` repris tant qu'il en reste » au §3.9, au §5 et à FW8, accordés en place) **Une seule règle pour le travail en file.** FW8 fait **une** tranche de `Dispatch` par passage, parcourt aussitôt ce qu'elle a marqué, et rend ce que `Dispatch` dit du travail restant (GI12 : vrai s'il en reste) ; `LoopSource::signaled(immediate)` rend `Rearm` : `Again`, la boucle de FW2 repasse sans attendre (messages et arrêt lus à délai nul, la source rappelée même sans signal), `Wait`, elle reprend l'attente, `StopWaitingHandle`, elle n'attend plus la poignée. **La façon dont la poignée se réarme n'est pas écrite** (GI12) : PW46, `non vérifiée`, avec un comportement qui tient dans tous les cas (travail restant repris sans signal ; poignée restée levée file vide **gardée** : retours immédiats et vides comptés, poignée déclarée bloquée au-delà de `input.gameinput.stuck_handle_wakes`, réglage neuf, 64 ; GameInput lu alors aux visées, rien perdu, dit). Le quota garde son sens : une tranche entre deux lectures des messages. Essais `gameinput_work_left_is_resumed_without_wait`, `gameinput_stuck_handle_falls_back_to_aims`, `gameinput_handle_rearms_after_dispatch` (CI de Windows) ; un entrelacement neuf | §3.9, §5, §6, §9, §10 (FW2, FW8, PW46, entrelacements), §12, §13.2, §14 (`win32-pont-L1`, `entrees-gameinput`, `entrees-L4`), esquisse |
| 12 | (**M3**) **La bibliothèque de GameInput n'est jamais déchargée avant la fin du processus.** Qu'aucun fil du moteur d'exécution n'exécute plus son code après la dernière interface rendue n'est écrit nulle part (GI12) : PW47, `non vérifiée`, refusée pour toujours d'ici sa lecture ; invariant 1 dit l'exception ; la session rend tout sauf le chargement ; **le premier moteur chargé reste celui du processus** (une réouverture le reprend par le même chemin ; une autre origine demandée est refusée, `runtime_fixed_for_process`, effet au redémarrage). Le coût, contre DEC-101 pour `input` éteint en marche, est un écart déclaré au §13.1 ; une alternative écartée au §11 ; essais `gameinput_runtime_stays_loaded_after_the_session`, `gameinput_reopens_the_same_runtime` (remplacent `gameinput_runtime_unloaded_after_last_interface`) | §3.9, §6, §10 (invariant 1, FW7, PW47, entrelacements), §11, §12, §13.1 |
| 13 | (**M4**) **Les fils propres du moteur d'exécution de GameInput, un écart déclaré**, comme ceux de gilrs : son fil de travail par défaut (priorité au-dessus de la normale, GI12) et ceux que la documentation ne dit pas, sous Windows, dès l'allumage d'`input` même sans manette et jusqu'à la fin du processus ; ce qui le lève : `gameinput_runtime_threads_counted` sur la CI de Windows (`task.thread.list`), C-5 sur une machine Windows, et, s'ils réveillent au repos sans manette, une question au mainteneur | §3.6, §6, §12, §13.1 |
| 14 | (**M5**) **Une manette posée qui produit des lectures : la conséquence entière, et deux gardes avec leur défaut.** Sans garde : le fil réveillé à la cadence des rapports, un enregistrement d'axe par bruit, le conducteur réveillé par le critère du neuf de `frame.md`, **tout le moteur qui redessine**. Gardes : `input.gamepad.axis_change_floor_permille` (réglage neuf, **4 ‰**, le pas d'un axe sur un octet ; ni lissage ni zone morte : la valeur écrite est la valeur lue, EX-12), appliqué à GameInput et à XInput ; `input.gameinput.wake_threshold_permille` passe de 0 à **`auto`, qui vaut le plancher** (le seuil analogique du rappel, `[à vérifier dans l'en-tête]`), avec les lectures visées en jeu. Ce qui reste au repos (un bruit au-dessus du plancher fait dessiner) : écart déclaré (§13.1, C-5) ; **C-5 et B6 mesurent par modèle ce qui part à l'image** (lectures, enregistrements, réveils du conducteur, images). Une zone morte au producteur est écartée (elle change la valeur ; la zone morte est un choix du jeu, §3.10) ; trois alternatives au §11 ; essais `resting_pad_noise_under_floor_writes_nothing`, `slow_drift_crosses_the_floor` | §3.9, §3.12, §4, §5, §6, §9, §11, §12, §13.1, §13.2 |
| 15 | (**M2**) **La portée réelle du repli, dite telle quelle** : le moteur d'origine de Windows ne porte vraisemblablement pas l'API v4 (GI6), et rien ne livre les fichiers de GameInput avant l'export de P8 : **pendant tout P2, le repli est vraisemblablement le cas général sous Windows**, sauf là où le redistribuable a été installé à la main ; la fin de l'écart est liée à la réponse de la question 9 (tranchée depuis : livrer les deux fichiers, DEC-273, point 22) et au lot d'export de P8 ; après P8, le repli ne reste qu'à un jeu qui retire les fichiers ou à une machine trop ancienne pour GameInput | §1, §2 (EX-11, EX-14), §3.9, §13.1, §13.2, §13.4 |
| 16 | (**m13**) **Le rappel d'appareils pendant son inscription** : en v4, l'énumération est toujours asynchrone, l'énumération bloquante est retirée (GI12, lu) ; l'état du rappel est épinglé et le répartiteur pris **avant** l'inscription : PW48 (tenue par la frontière), un entrelacement, l'essai `gameinput_device_callback_state_pinned_before_registration` ; PW35 précisée. **Comptes** : 70 préconditions, 38 `non vérifiées` (Windows 29), 32 tenues (Windows 17) ; 18 fonctions, **dont 16 codées en P2 d'office, FW1 seulement si B1 la demande, FW9 en P7** | §3.9, §10 et son annexe |
| 17 | (**m4, m9**) **Sans fenêtre, `auto` vaut `off`** pour les manettes (raison `no_window_auto_off`) : un serveur dédié ne charge ni GameInput ni fil ; un outil sans fenêtre nomme le chemin ; §3.19 accordé au §3.6 ; **`native` sous Android** : les événements de manette du système, par winit et `android-activity` ; **`xinput` hors de Windows** : lu comme `auto` et dit (`path_not_on_this_system`), sans refuser le réglage ; essais `windowless_auto_loads_no_pad_path`, `xinput_path_off_windows_reads_as_auto` | §3.6, §3.9, §3.19, §4, §9, §12 |
| 18 | (**M8**) **L'écart à DEC-142 (3) pour le code de Windows, nommé** (§13.1) : sans la bibliothèque standard des cibles Windows sur la machine, aucun code propre à Windows n'est compilé avant sa fusion (la CI ne tourne qu'aux portes, DEC-089 ; une branche de lot ne se pousse pas, DEC-085) ; **règle de fusion** : avec la question 10 tranchée (a), `cargo check` et `cargo clippy` des deux cibles Windows sur le Mac avant chaque fusion ; tranchée (b) ou (c), le lot fusionne sans compilation pour Windows, la CI de Windows le compile à la porte de P2, et le rapport dit que DEC-142 (3) n'est pas tenue pour le code de Windows jusque-là (attendre la porte sur sa branche ne compilerait rien de plus) | §13.1, §13.4 (question 10), §14 (`entrees-gameinput`) |
| 19 | (**m11, m12**) **Les questions 9 et 10, réécrites** pour quelqu'un qui n'est pas expert : deux fichiers et non un (l'écart avec ce qui a été dit à DEC-268, signalé), le rôle de chacun (le programme d'aide ne sert que le clavier et la souris, donc ici qu'à éviter le vol de l'accès à la souris, PW44), l'option « le premier fichier seul » ajoutée (d) et l'ancienne (d) devenue (e) ; le rapprochement avec `libudev` retiré ; le coût de la copie posée à côté du jeu dit en (a) ; **ce que coûte de ne rien livrer, et que pendant tout P2 rien n'est livré quelle que soit la réponse** ; le paquet téléchargé effacé après lecture (DEC-131) ; ce que (b) et (c) laissent non compilé (DEC-142 (3)). **Le design tient quelle que soit la réponse** : un réglage du projet de l'export de P8 dit ce qui est livré, et son défaut suit la réponse (§13.6) ; le moteur prend ce qu'il trouve sur la machine | §13.4, §13.6 |
| 20 | (**M6, m8**) **Les lots ne se chevauchent plus** : `crates/t3dd_input/src/native/mod.rs` passe à `entrees-gameinput` (le premier qui y range un fichier) et devient un fichier de rangement de la règle de partage, où `entrees-L4` ajoute ses lignes ; la règle de partage gagne les lignes de manifeste d'un lot (DEC-234) : `entrees-gameinput` écrit les deux options de `windows` de son chargeur dans `crates/t3dd_win32_bridge/Cargo.toml` et la dépendance de Windows de `t3dd_input` à `t3dd_win32_bridge` ; `entrees-L4` y ajoute `rusty-xinput` ; la ligne de sommaire du manuel (`docs/manual/README.md`) est écrite par l'agent qui conduit à la fusion ; `src/native/axis_floor.rs` neuf à `entrees-gameinput` ; 25 lots, inchangé | §14 |
| 21 | (**m5, m6, m7, m10**) La session de la frontière s'appelle **`GameInputSession`** (la table des états de `t3dd_input` garde `GameInputPads`) ; la règle « à version égale, celui du jeu, puis l'installé, puis celui de Windows » est dite **choix de ce design**, pas de GI4, et **un candidat qui échoue laisse essayer le suivant** (essai `gameinput_failed_candidate_tries_the_next`) ; les libellés de boutons ne citent plus GI3 (`[à vérifier dans l'en-tête]`) ; `gameinput_rest_wakes_nothing` dit ce qu'il vérifie hors de Windows (la visée `due` rend `None`, aucune tranche, rien d'écrit) ; « aucun appui perdu » dit **la limite du matériel** (un appui plus bref que l'intervalle des rapports n'est dans aucune lecture) ; ce qu'alloue GameInput, sur **son propre tas** que l'allocateur de C-2 ne voit pas, relevé **hors du processus** par la CI de Windows (croissance de la mémoire privée, dite comme telle) ; la source GI12 (pages de Microsoft lues le 2026-11-30) | §1, §2, §3.2, §3.9, §6, §10, §12, §14, esquisse |
| 22 | (**la réponse du mainteneur à la question 9**, 2026-11-30 vers 15 h 30, par questionnaire ; **DEC-273**) **« Livrer les deux fichiers »** : la licence de Microsoft est admise pour les deux fichiers du moteur d'exécution de GameInput, et pour eux seuls (ni crate, ni code compilé : `deny.toml` ne change pas) ; l'export Windows de P8 les pose à côté de chaque jeu, avec leur licence jointe ; **le réglage du projet de l'export vaut « livrés » par défaut**, et le retirer est dit ; **l'auteur est prévenu** à chaque export qui les livre, par un avis nommé dans le résultat de la commande d'export (terminal, MCP, UTCP) et dans le panneau d'export de l'éditeur (ce que la licence demande à la licence du jeu, les données d'usage possibles vers Microsoft, comment les retirer), et par la page d'export du manuel ; la page `docs/manual/gamepads.md` le dit dès `entrees-gameinput`. **L'écart du repli reste dit tel quel pour tout P2** : l'export qui pose les fichiers n'arrive qu'en P8 ; d'ici là, un développeur pose GameInput lui-même (le redistribuable installé par la commande que Microsoft donne pour le développement, GI5, ou les deux fichiers du paquet copiés à côté de l'exécutable), sans que ce design télécharge ni n'installe rien. Après P8, le repli ne reste qu'à un jeu qui retire les fichiers, à une machine trop ancienne pour GameInput, ou à un échec de chargement. **La question 10 reste ouverte**, posée au départ du lot avec les tailles | §10 (ligne de licence), §13.1, §13.2, §13.4 (questions 9 et 10), §13.6 (export), §14 (`entrees-gameinput`) |
| 23 | (**M7 et m2, la part de ce design** ; avec `frame.md` amendement 22, dont la part du conducteur est écrite par son architecte) **L'étage hors écran et la première image après le repos.** (1) Au §3.19, l'étage hors écran de `present` est cadencé par le minuteur de son fil de présentation, qui est **son signal** : il suit le protocole du repos du §3.12 (`running`, `dated`, `paused`), son `next_due` vaut `None`, et une demande datée au repos y est servie par le minuteur en `dated`, à son heure ; il n'est pas un étage « qui suit `next_due` » de `frame.md` point 10 (a) (3), qui ne vaut que pour un étage sans fil de présentation (l'étage d'essai de P1) : les deux designs disent la même chose. Essai `offscreen_dated_request_served_by_its_timer` (`presentation-L2`). (2) Au §3.12, **`rest(true)` baisse le drapeau « l'image peut partir »** et fait oublier au fil la dernière mise à jour du signal : la première image après le repos part sur le signal repris, jamais sur un drapeau ou une heure du lien d'avant la pause (essai `first_image_after_rest_within_one_period`, complété) | §3.12, §3.19, §14 (`presentation-L2`) |
| 24 | **Ce que la troisième conformité a trouvé pour ce design** (au commit `4e619e39` ; non conforme : 0 bloquant, 8 majeurs, 13 mineurs, dont M7, m1, m2, m3 hors de ce design) : M1 (le travail en file) : point 11 ; M2 (la portée du repli) : point 15 ; M3 (le déchargement) : point 12 ; M4 (les fils de GameInput) : point 13 ; M5 (une manette posée) : point 14 ; M6 (les lots) : point 20 ; M8 (DEC-142 (3)) : point 18 ; m4, m9 : point 17 ; m5, m6, m7, m10 : point 21 ; m8 : point 20 ; m11, m12 : point 19 ; M7 et m2, la part de ce design (l'étage hors écran, le drapeau baissé au repos) : point 23 ; la réponse à la question 9 (DEC-273), arrivée pendant la reprise : point 22. **Les trois faits qui cassaient le design s'ils étaient faux** : le réarmement de la poignée, non écrit (GI12), **tenu dans tous les cas** par le point 11 ; aucun fil après la dernière interface, non écrit, **rendu sans objet** par le point 12 (jamais de déchargement) ; le rappel d'appareils pendant l'inscription, **établi** pour la v4 (asynchrone, GI12) et tenu de toute façon par l'état épinglé (point 16). **Écarté, avec la raison** : vider toute la file à chaque réveil (le quota perdrait son sens, la souris attendrait une rafale entière) ; passer au repli quand la poignée est bloquée (le repli perd des appuis, les visées n'en perdent aucun) ; une zone morte au producteur (elle change la valeur, EX-12) ; ne compter comme neuf que ce qui change la carte (un second chemin de la carte sur chaque producteur) ; refuser `xinput` hors de Windows (un même projet doit servir partout) ; écrire ici la part du conducteur de M7, m1, m2 (`frame.md`) et m3 (`workspace.md`) : elle est écrite dans leurs designs | — |
| 25 | (**2026-11-30, quatrième conformité, M-P2** ; **complète** le point 11) **`Rearm::Again` ne peut plus faire tourner la boucle sans fin.** Un `Dispatch` qui dirait « il reste du travail » sans rien livrer ferait repasser la boucle sans attendre, un cœur à 100 %, au repos, sans que la garde du point 11 ne compte rien. La garde compte maintenant **les passages de suite qui n'ont rien livré** (aucune lecture, aucun avis), **qu'ils viennent d'un retour d'attente immédiat ou d'un `Again`** ; au-delà de `input.gameinput.stuck_handle_wakes` (64), la poignée est déclarée bloquée **pour la session** et GameInput lu aux visées, où une tranche qui laisse du travail attend la visée suivante. PW46, l'entrelacement, FW8, la ligne du réglage, le §13.2 et l'essai `gameinput_stuck_handle_falls_back_to_aims` (le quatrième cas) accordés | §3.9, §9, §10, §12, §13.2, §14 |
| 26 | (**M-P1** ; **remplace** la forme du plancher du point 14 et le seuil `auto` au plancher) **Le plancher des axes devient un plancher de réveil, qui ne fausse aucune valeur lue, sur toutes les plateformes.** (a) La case de l'appareil prend **toujours** la valeur lue, exacte ; la frontière et l'image lisent la valeur d'un axe absolu dans la case. (b) Le plancher ne décide que de l'**événement** (l'enregistrement qui réveille le conducteur et fait dessiner) : écart d'au moins le plancher au dernier enregistrement, **ou une borne de la course, ou le neutre**, toujours écrits (une gâchette relâchée pas à pas finit à 0, et l'événement part). (c) **Défaut 3 ‰**, sous le pas d'un axe sur un octet, pour qu'un pas réel soit toujours un événement. (d) **Tout producteur de manettes** l'applique (GameInput, XInput, gilrs, GameController, Android), par `axis_moved` d'`entrees-L2`. (e) La lecture d'EX-3 pour les axes est dite : un axe est un état lu exact ; un changement sous le plancher est dans la case, pas dans l'anneau. (f) **Le seuil de réveil de GameInput revient à 0 par défaut** : la référence à laquelle GameInput le compare n'est pas écrite, et un retour au neutre par petits pas pourrait laisser une valeur fausse ; par défaut, une manette posée et bruitée sous le plancher réveille donc le fil de GameInput à chaque lecture, sans événement (déclaré au §6 et au §13.1). Essais `trigger_released_step_by_step_reads_zero`, `axis_value_read_is_exact_under_the_floor` ; trois alternatives au §11 | §3.9, §3.12, §4, §5, §6, §9, §11, §12, §13.1, §13.2, §14 |
| 27 | (**m-P5**, et ce que le point 26 demande) **Ce qui sert toutes les plateformes n'attend plus la question 10.** `pad_path` (le choix du chemin, pur), `axis_floor` et les réglages `input.gamepad.path`, `input.gamepad.fallback`, `input.gamepad.axis_change_floor_permille` passent à **`entrees-L2`**, qui crée `src/native/mod.rs` ; `entrees-L3` et `fenetre-L2` l'attendent (`axis_moved`) ; **`entrees-L4` n'attend plus `entrees-gameinput`** : le chemin des manettes de la machine de mesure (GameController) n'attend plus une question de téléchargement pour Windows ; c'est `entrees-gameinput`, après `entrees-L4`, qui branche sa session à la boucle de FW2 par une ligne de `native/windows.rs` (règle de partage), et `entrees-L4` qui ajoute la table des dépendances de Windows de `t3dd_input` ; sous Windows, d'ici `entrees-gameinput`, le repli sert, dit. Les essais du choix du chemin passent à `entrees-L2` ; celui de bout en bout du repli reste à `entrees-gameinput` sous le nom `gameinput_missing_runtime_falls_back`. 25 lots, inchangé | §12, §14 |
| 28 | (**m-P3**) **Un candidat chargé qui échoue reste chargé et n'est plus jamais appelé** (même raison que PW47) ; deux bibliothèques de GameInput peuvent alors vivre dans le processus : PW49, `non vérifiée` (71 préconditions, 39 `non vérifiées`, Windows 30) ; « le premier chargé » devient **« le premier qui a servi »** | §3.9, §10 et son annexe, §14 |
| 29 | (**M-P4, m-P1, m-P4**) **Ce que le Mac compile pour Windows, dit tel quel.** Avec la seule bibliothèque standard des cibles Windows, le Mac compile la frontière `t3dd_win32_bridge` ; **pas le code de Windows des crates qui tirent l'allocateur** (`t3dd_input` par `t3dd_collections` et `t3dd_alloc` : le C de `mimalloc` demande un compilateur C pour Windows et le kit de développement de Windows, sous licence de Microsoft) ; DEC-142 (3) n'y est donc tenue que pour la frontière ; une option de l'allocateur par cible le lèverait sans téléchargement. Écrit au §13.1, à la question 10 ((3) et (a)) et au critère de fin d'`entrees-gameinput`. La question 10 nomme le paquet et son site, la source du (3) et ce qu'est une empreinte. La règle de fusion du code de Windows ne vaut ici que pour les lots de ce design ; pour les autres, une demande au plan et à `gpu.md` (§13.6) | §13.1, §13.4, §13.6, §14 |
| 30 | (**M-P3**) **La question 11 au mainteneur** (§13.4) : la bibliothèque de GameInput jamais déchargée touche la promesse « un module éteint ne coûte rien » (DEC-101), que DEC-233 laisse au mainteneur ; trois options, (a) recommandée : l'accepter jusqu'à la lecture de PW47 ; la question est posée avec la question 10, au départ du lot, avant tout code, et le lot ne fusionne pas avant la réponse ; la question dit aussi qu'une version refusée reste chargée (point 28) | §13.1, §13.4 |
| 31 | **Ce que la quatrième conformité a trouvé pour ce design** (au commit `89f5f747` ; à reprendre : pour ce design 4 majeurs, 6 mineurs) : M-P1 : point 26 ; M-P2 : point 25 ; M-P3 : point 30 ; M-P4 et m-P1 : point 29 ; m-P2 (`Rearm` à trois valeurs aux deux endroits, la poignée bloquée pour la session) : FW2, ligne `win32-pont-L1` du §14, point 25 ; m-P3 : point 28 ; m-P4 : point 29 ; m-P5 : point 27 ; m-P6 (les membres en double des lignes `entrees-L1` à `entrees-L4`) : nettoyés en place ; la part de M-F1 qui est ici (une heure datée tenue n'est jamais retirée par `rest(true)`) : §3.12 point 2. DEC-273 jugée écrite fidèlement : rien changé. **Écarté, avec la raison** : garder le plancher à 4 ‰ en disant qu'un pas sur un octet n'est pas écrit seul (une valeur fausse resterait possible, refusée par le point 26) ; appliquer le plancher aux seuls chemins de Windows (DEC-148) ; décharger un candidat échoué (même raison que PW47) ; une option (d) de la question 10 pour le compilateur C et le kit de Windows (non demandée tant que l'option de l'allocateur par cible n'est pas pesée ; dite dans la question) | — |

**Esquisse des signatures** (en plus de celles du §4) :

```rust
// --- t3dd_win32_bridge, src/gameinput/ (amendment 12; #[cfg(windows)]; the only place GameInput is called) ---
pub enum RuntimeSource { Auto, System, Installed, BesideGame }               // input.gameinput.runtime_source
pub enum RuntimeOrigin { System, Installed, BesideGame }
pub struct RuntimeInfo { pub origin: RuntimeOrigin, pub file_version: [u16; 4], pub api_version: u32 }
pub enum PadRuntimeMissing { NoRuntime, ApiRefused, WrongMachine, LoadFailed(i32), RuntimeFixedForProcess }   // the reason of the last candidate tried; every candidate tried is listed (point 11 of this amendment's third pass)
pub struct PadInfo<'a> { pub name: &'a str, pub vendor_id: u16, pub product_id: u16, pub stable_id: [u8; 32], pub is_gamepad: bool }
pub struct PadState {                                                         // plain values copied out of GameInput; never a native pointer
    pub buttons: u32, pub triggers: [f32; 2], pub sticks: [[f32; 2]; 2],
    pub other_buttons: [u64; 8], pub other_axes: [f32; 16],                   // Fixed (format): BUTTON_CODES and AXIS_CODES of t3dd_input, checked at compile time there
}
pub trait PadSink {
    fn attached(&mut self, slot: u16, info: &PadInfo<'_>);
    fn reading(&mut self, slot: u16, at_us: u64, state: &PadState);           // GameInput microseconds; t3dd_input converts with the clock pair
    fn detached(&mut self, slot: u16);
    fn history_lost(&mut self, slot: u16, current: &PadState);
}
pub struct DrainReport { pub readings: u32, pub notices: u32, pub history_lost: u32, pub gameinput_now_us: u64, pub monotonic_now_ns: u64, pub work_left: bool, pub empty_wakes_in_a_row: u32, pub handle_stuck: bool }   // one Dispatch slice per call
pub struct GameInputSession { /* not Send: the main interface of GameInput (v4), the dispatcher and its wait handle, two callback tokens, the pinned callback state, the slots; the library load is never given back (invariant 1) */ }
impl GameInputSession {
    pub fn open(source: RuntimeSource, slots: u16, wake_threshold: f32, stuck_wakes: u32) -> Result<GameInputSession, PadRuntimeMissing>;   // FW7
    pub fn runtime(&self) -> RuntimeInfo;
    pub fn drain(&mut self, sink: &mut dyn PadSink, quota_us: u64) -> DrainReport;                                    // FW8: one slice, then the walk
    pub fn source<'a>(&'a mut self, sink: &'a mut dyn PadSink, quota_us: u64) -> PadLoopSource<'a>;                    // FW8, waited by FW2
    // FW9, written for P7, not coded in P2: pub fn set_rumble(&mut self, slot: u16, motors: [f32; 4]);
}
pub struct PadLoopSource<'a> { /* the session, the sink and the quota, for one run of the loop */ }
// --- t3dd_win32_bridge, written by win32-pont-L1 ---
pub enum Rearm { Wait, Again, StopWaitingHandle }   // Again: call me back with no wait; StopWaitingHandle: the handle is declared stuck (amendment 12, point 11)
pub trait LoopSource: sealed::Sealed { fn wait_handle(&self) -> LoopHandle<'_>; fn signaled(&mut self, immediate: bool) -> Rearm; }   // LoopHandle has no public constructor; immediate: the handle was already set when the wait began

// --- t3dd_input (amendment 12) ---
pub(crate) struct PadPathSettings { pub path: GamepadPathSetting, pub fallback: FallbackSetting, pub runtime_source: RuntimeSourceSetting, pub dispatch_quota_us: u32, pub wake_threshold_permille: u16, pub axis_change_floor_permille: u16, pub stuck_handle_wakes: u32 }   // point 26: wake threshold 0 by default; point 27: the choice of the path and the floor live in entrees-L2
pub(crate) enum GameInputAvailability { Opened, Missing(PadPathReason), NotOnThisSystem }   // t3dd_input's own values on every target (the boundary's types exist under Windows only); NotOnThisSystem: every target but Windows
pub(crate) fn choose_pad_path(settings: &PadPathSettings, has_window: bool, gameinput: GameInputAvailability) -> (PadPath, PadPathReason);   // pure; the test source drives it everywhere; no window: auto reads as off
```

**Conformité de cet amendement** : relu par la troisième conformité des designs du chemin (au commit `4e619e39` : non conforme, 0 bloquant, 8 majeurs, 13 mineurs) ; ses constats pour ce design sont repris par les points 11 à 21, 23 et 24, et la réponse du mainteneur à la question 9 (DEC-273) par le point 22, le 2026-11-30 ; puis par une quatrième conformité (au commit `89f5f747` : à reprendre, 4 majeurs et 6 mineurs pour ce design), reprise le même jour par les points 25 à 31 ; à relire par une quatrième conformité ; rien de ce qu'il écrit n'est sur le chemin de la première fenêtre.

**Amendement 13 (2026-11-30, validé par DEC-233 et DEC-270 après sa conformité)** : il consigne le balayage de la colonne « Destructrice ? » du §9 que demandent la réponse du mainteneur à la question 11 de `commandes.md` (DEC-270 : une action qui ne peut pas s'annuler est permise, avec un avertissement et un accord ; **là où garder de quoi revenir coûte peu, le moteur le garde**) et `commandes.md` amendement 43 (points 60, 62, 67, 69, 73) ; avec les troisième et quatrième conformités de ces amendements (M3 ; N1, m5, m6). Il ne touche que les lignes de la table des commandes du §9 ; l'amendement 12 n'est pas touché. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Les lignes accordées en place au §9**, une par une : `window.set` (oui ; le résultat rend les valeurs d'avant, `undone_by = "window.set"`) ; `window.destroy` (oui ; le résultat rend de quoi la recréer, `undone_by = result` : `window.create`, une fenêtre équivalente sous un identifiant neuf) ; `input.map.reload` (oui ; quand le fichier a changé, la version que la mémoire tient est gardée en copie d'origine `discarded` par le travail de fond qui le relit, `commandes.md` amendement 43 point 68 (c) ; `undone_by = result` : `backup.restore`, puis `input.map.reload`) ; `input.situation.set` (oui ; les situations d'avant, `undone_by = "input.situation.set"`) ; `input.row.set`, `input.row.remove`, `input.row.clear`, `input.shape.set` (oui ; `undone_by = "backup.restore"`, la copie gardée par `replace_files`, son rang rendu par le résultat ; le registre de réglages relit le fichier remis, `reglages.md` §9 ; N1 de la quatrième conformité : `setting.file.restore`, d'abord écrite ici, n'existe pas) ; `present.latency.export` (oui sur un fichier qui existe, `undone_by = "backup.restore"`) ; `xr.session.destroy` (oui, marque `no_way_back`, sans accord de plus : la session ne revient pas, `xr.session.create` en ouvre une neuve). **Ne sont pas destructrices** : `window.create`, `window.display.reread`, `input.event.simulate`, `input.element.wait`, `present.output.reread`, `present.milestone.add`, `xr.session.create` (elles ajoutent ou relisent), les `observe`, et `present.output.restart` (point 2) | §9 |
| 2 | (**m5 de la quatrième conformité, juste** : la ligne remettait à zéro un compteur sous la marque, alors que `task.counter.clear` a reçu une base pour la même raison, `ordonnanceur.md` amendement 33) **`present.output.restart` lancée de dehors pose une base** pour le compte qui borne les reprises internes (`present.output.max_restarts`), au lieu de l'effacer : la politique compte depuis la base ; `present.status` lit aussi le total depuis la création de la sortie. Rien n'est retiré : la commande n'est pas destructrice. Coût : un entier de plus par sortie, écrit à la commande, lu par `present.status` ; rien par image. Essai : `outside_restart_keeps_the_total_count` | §9, §3.7 |
| 3 | **Les lots** : chaque commande est déclarée par le lot qui la déclare au §14, avec son `way_back` ; un lot qui part avant la fusion de `commandes-destruction-annulable` (le champ `way_back` n'existe pas encore) déclare la commande sans le champ, et le premier lot de ce design qui part après cette fusion pose le champ, par exception, sur les seules lignes de déclaration ; la colonne du §9 fait foi d'ici là `[à vérifier par l'agent qui conduit : l'ordre des lots du chemin de la première fenêtre]` ; la base du point 2 est au lot qui code `present.output.restart` | §14 |

**Amendement 14, « Les surfaces du système (DEC-275) » (2026-11-30, écrit par l'architecte en brouillon ; il attend la validation du mainteneur)** : l'éditeur est une application de bureau qui emploie le système, pas une page (DEC-275, avec DEC-272, DEC-081, DEC-274, DEC-265, DEC-142, DEC-148, DEC-083, DEC-086). Ce design tient le fil principal, les fenêtres et leurs crates-frontière : il écrit donc **la couche du système**, c'est-à-dire comment le moteur offre, plateforme par plateforme, les fenêtres à notre en-tête, les surfaces sans bordure, le menu du clic droit, les alertes, les boîtes « ouvrir / enregistrer », les notifications, les bulles, le glisser-déposer avec le bureau et la place de chaque fenêtre d'une session à l'autre. **Quel objet de l'interface relève de quelle ligne de DEC-275 n'est pas écrit ici** : c'est `interface-de-jeu.md` (repris en ce moment) ; ce design lui offre les moyens (point 13). Entrées : `docs/specs/editeur.md` §17 (INV-12 à 16, CL-15 à 24, EDT-F18 à F32, EX-15 à 26, Q-16 à 25), la demande 26 de la seconde conformité de `interface-de-jeu.md` (son §4) et les demandes 4, 5, 6, 7, 23 et 24 de son §13.5, la section H de l'inventaire de l'aperçu (étape 19). **Aucune promesse n'est retirée** (DEC-264) : les commandes `window.*`, les fils, le cycle de vie du §3.7, la règle « seul le fil principal parle au système de fenêtres » (§3.6) restent tels quels ; ce qui suit s'y ajoute. Lecture faite pour cet amendement : en-tête, §1, §2, §3.1 à §3.8, §3.16, §3.18 à §3.20, §9 (domaine `window`, réglages `window.*`), §10 (choix, licences, frontières, liste des marques de l'annexe), §13.4 (questions 9 à 11), §14 (tête), §15 (amendements 12 et 13, non touchés), §16 ; le reste du design (§3.9 à §3.15, §3.17, §4 à §8, §11, §12, la fin de l'annexe du §10) n'a pas été relu en entier pour cet amendement, faute de place, et ne change pas. Le statut et le bloc « Validation » ne changent pas.

**14.0 Sources lues le 2026-11-30** (aucune requête n'a porté le nom du projet, du moteur ni du mainteneur ; un fil de forum n'est jamais une source d'autorité) :

| Repère | Source | Adresse |
|--------|--------|---------|
| DS1 | docs.rs, `Window` de winit 0.30.13 : `drag_window` et `drag_resize_window` sûrs (le second refusé sous macOS), `show_window_menu` **seulement sous Windows** (sans effet sous macOS, X11, Wayland), `set_cursor_hittest` sûr (la fenêtre laisse passer le pointeur), `set_outer_position`, `set_visible` et `focus_window` **sans effet sous Wayland**, `set_enabled_buttons` absent sous X11 et Wayland, `set_window_level`, `current_monitor`, `request_user_attention` | https://docs.rs/winit/0.30.13/winit/window/struct.Window.html |
| DS2 | docs.rs, `WindowAttributesExtWindows` de winit 0.30.13, toutes sûres : fenêtre propriétaire (`with_owner_window`), hors de la barre des tâches (`with_skip_taskbar`), ombre du système sans décorations (`with_undecorated_shadow`), coins de Windows 11 (`with_corner_preference`), menu Win32 attaché (`with_menu`), dépôt de fichiers actif par défaut (`with_drag_and_drop`) | https://docs.rs/winit/0.30.13/winit/platform/windows/trait.WindowAttributesExtWindows.html |
| DS3 | docs.rs, `WindowAttributesExtMacOS` de winit 0.30.13, toutes sûres : barre de titre transparente, titre caché, contenu sous la barre (`with_fullsize_content_view`), boutons cachés ou non, ombre, clic qui traverse (`with_accepts_first_mouse`) ; écrasées par `with_decorations` | https://docs.rs/winit/0.30.13/winit/platform/macos/trait.WindowAttributesExtMacOS.html |
| DS4 | docs.rs, `WindowAttributesExtX11` de winit 0.30.13, toutes sûres : genre de fenêtre (`_NET_WM_WINDOW_TYPE`, `with_x11_window_type`), fenêtre hors du gestionnaire (`with_override_redirect`), fenêtre enchâssée | https://docs.rs/winit/0.30.13/winit/platform/x11/trait.WindowAttributesExtX11.html |
| DS5 | muda 0.22.0 (2026-11-25 ; 0.21.2 du 2026-10-08 est dans le cache de la machine), Apache-2.0 OR MIT, 142 713 octets : le menu ouvert en un point (`ContextMenu`) est **`unsafe` sous Windows** (`show_context_menu_for_hwnd`, « la poignée doit être une fenêtre valide ») et **sous macOS** (`show_context_menu_for_nsview`, « un pointeur vers une vue valide ») ; sous Linux, seulement pour une fenêtre GTK ; l'appel rend vrai si une rangée est choisie, le choix arrive par le gestionnaire d'événements, **un seul par processus** ; sous macOS les menus ne s'emploient que sur le fil principal ; lu aussi dans le source 0.21.2 du cache (`context_menu.rs`, lignes 30, 45, 55, 74, 121) | https://docs.rs/muda/0.22.0/muda/trait.ContextMenu.html ; https://docs.rs/crate/muda/latest/source/src/context_menu.rs ; https://crates.io/api/v1/crates/muda |
| DS6 | rfd 0.18.0 (2026-11-07), MIT, 64 282 octets (dans le cache de la machine) : options par défaut `xdg-portal` et `wayland` ; sous Linux, le portail passe par **`libdbus-1` chargée à l'exécution** (`dlopen`, source du cache, `portal/ffi.rs` ligne 201), et les boîtes de message exigent le programme `zenity` ; `common-controls-v6` pour la boîte de tâche de Windows ; sous macOS une boîte avec une fenêtre parente est une **feuille** (`beginSheetModalForWindow`, source du cache, `message_dialog.rs` ligne 97, `panel_ffi.rs` ligne 82), sans parente une boucle modale ; sous Windows la forme asynchrone crée **un fil par boîte** (`std::thread::spawn`, `win_cid/file_dialog.rs` ligne 23) | https://docs.rs/rfd/0.18.0/rfd/ ; https://docs.rs/crate/rfd/0.18.0/source/Cargo.toml.orig ; https://crates.io/api/v1/crates/rfd/0.18.0/dependencies |
| DS7 | Microsoft, « Support snap layouts for desktop apps on Windows 11 » (2026-06-16) : avec une barre de titre à soi, répondre `HTMAXBUTTON` au test de zone (`WM_NCHITTEST`) sur le bouton agrandir fait venir le menu d'ancrage ; largeur minimale conseillée : au plus 500 pixels effectifs | https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/ui/apply-snap-layout-menu |
| DS8 | Microsoft, « Custom Window Frame Using DWM » (mis à jour le 2025-03-11) : retirer le cadre par `WM_NCCALCSIZE`, garder déplacement et redimensionnement par `WM_NCHITTEST` ; les boutons dessinés par le gestionnaire de fenêtres ne se voient que là où les pixels du client ont un alpha nul | https://learn.microsoft.com/en-us/windows/win32/dwm/customframe |
| DS9 | Microsoft, notifications d'une application non empaquetée : un identifiant d'application (AUMID) inscrit au registre (`…\Software\Classes\AppUserModelId\<AUMID>`, nom affiché, icône, activateur COM pour un clic quand l'application est fermée) ; la clé exacte (machine ou utilisateur) `[à vérifier]` par le lot | https://learn.microsoft.com/en-us/windows/apps/design/shell/tiles-and-notifications/send-local-toast-other-apps |
| DS10 | forum des développeurs d'Apple, fil n° 724249 et suivants (pas une source d'autorité ; rapports concordants) : le centre de notifications, appelé d'un processus **sans identifiant de paquet**, lève une exception (« bundleProxyForCurrentProcess is nil ») | https://developer.apple.com/forums/thread/724249 |
| DS11 | docs.rs, `objc2-user-notifications` 0.3.2, Zlib OR Apache-2.0 OR MIT, 12 257 octets : le centre, la demande d'autorisation et l'envoi d'une notification sont **sûrs** ; le délégué (montrer une notification quand l'éditeur est devant, recevoir le clic) demande une classe à nous qui réalise un protocole du système, ce que `objc2` marque `unsafe` ; la version 0.2.2, seule dans le cache, est d'une génération antérieure d'`objc2` | https://docs.rs/objc2-user-notifications/latest/objc2_user_notifications/struct.UNUserNotificationCenter.html ; https://crates.io/api/v1/crates/objc2-user-notifications |
| DS12 | `drag` 2.1.1 (2026-05-01), Apache-2.0 OR MIT, 49 809 octets : commencer un glisser du système depuis une fenêtre, **sûr** sous Windows et macOS (une fenêtre qui donne sa poignée) ; sous Linux seulement par GTK, **inutilisable avec winit** | https://docs.rs/drag/latest/drag/ ; https://crates.io/api/v1/crates/drag |
| DS13 | `ashpd` 0.14.3 (2026-11-21), MIT, 135 586 octets : les portails du bureau (choix de fichiers, notification, réglages) en Rust sûr sur `zbus` 6.5.0 (2026-11-20), MIT, 549 898 octets | https://crates.io/api/v1/crates/ashpd ; https://crates.io/api/v1/crates/zbus |
| DS14 | `x11rb` 0.14.0 (2026-07-16), MIT OR Apache-2.0 : le protocole X11 en Rust sûr ; winit 0.30.13 tire la 0.13 (0.13.2 dans le cache) | https://crates.io/api/v1/crates/x11rb |
| DS15 | `windows-registry` 0.100.0 (2026-09-03), MIT OR Apache-2.0, 13 829 octets : le registre de Windows derrière une interface sûre | https://crates.io/api/v1/crates/windows-registry |
| DS16 | protocole `xdg-shell` de Wayland : une surgissante (`xdg_popup`) se place **par rapport à sa parente** par un positionneur qui sait basculer (`flip_x`, `flip_y`) et glisser (`slide_x`, `slide_y`) ; la surgissante qui « prend » a le clavier et se ferme au clic dehors (`popup_done`) ; `xdg_toplevel` offre `move`, `resize`, `show_window_menu` ; aucune requête ne place une fenêtre de niveau supérieur | https://wayland.app/protocols/xdg-shell |
| DS17 | recherche « winit xdg_popup popup window support wayland » : **aucune** prise en charge des surgissantes dans winit trouvée ; le source d'une crate tierce note que `with_parent_window` est sans effet sous Wayland (pas une source d'autorité) | https://docs.rs/crate/saudade/0.3.0/source/src/app.rs |
| DS18 | `arboard` 3.7.0 (2026-10-15), MIT OR Apache-2.0 (déjà retenu par `interface-de-jeu.md` pour le presse-papiers) ; `notify-rust` 4.19.0 (2026-11-08), MIT OR Apache-2.0 (Linux par D-Bus ; macOS par une autre crate qui compile de l'Objective-C) | https://crates.io/api/v1/crates/arboard ; https://crates.io/api/v1/crates/notify-rust |

**14.1 Un module neuf, `system_ui`, et la place de chaque chose.** Les surfaces du système servent l'éditeur et les outils, presque jamais un jeu livré : elles vivent dans un **module au choix** (DEC-101) `system_ui`, crate neuve **`t3dd_system_ui`** en couche 2, qui requiert `window`. **Actif par défaut pour l'hôte « éditeur »**, absent par défaut de l'hôte « jeu » (un jeu fenêtré qui veut un menu du clic droit ou une notification le prend) ; non choisi, ni `muda`, ni `rfd`, ni `zbus`, ni `drag`, ni la partie « surfaces » des frontières ne sont compilés dans le jeu ; choisi mais éteint, aucun appel, aucun fil, aucune fenêtre en réserve (essai `system_ui_off_costs_nothing`). Il parle au système **sur le fil principal seulement**, comme `window` (§3.6) : `window` déclare `offers("main_thread_hooks")` (le mécanisme d'offre de `core.md` amendement 25, comme l'anneau de l'amendement 7), `system_ui` le prend à sa préparation et y inscrit son service, que la boucle appelle à chaque lot de demandes, et son crochet de création de fenêtre (le `WindowCreationHook` de la demande 5 de `interface-de-jeu.md`, que ce design accepte). Un nouveau trait de la couche du système, à côté des quatre du §3.20 : **`ShellBackend`** (menus ouverts en un point, alertes, boîtes de fichiers, notifications, bulles, glisser du système), réalisé par plateforme et par le kit d'une console ; tout le reste (règles, placement, réserve, commandes, réglages) est commun.

```text
// t3dd_system_ui — sketches only
pub enum WindowRole { Main, Editor, Dialog { modal_for: Option<WindowId> }, Popup { opener: WindowId }, Tip { opener: WindowId } }
pub enum HeaderZoneKind { Drag, Minimize, Maximize, Close, Client }
pub struct HeaderZone { pub rect_px: PxRect, pub kind: HeaderZoneKind }
pub struct HeaderMapWriter;   // one per window, held by the interface; publish(&[HeaderZone]) -> Result<(), HeaderMapFull>
pub struct HeaderMapReader;   // read on the main thread by the hit test; never waits, never allocates
pub struct PopupRequest { pub opener: WindowId, pub anchor_px: PxRect, pub prefer: PopupSide, pub min_width_px: u32, pub size_px: PxSize }
pub struct PopupPlaced { pub window: WindowId, pub rect_px: PxRect, pub side: PopupSide, pub display: DisplayKey }
pub struct AlertRequest { pub parent: Option<WindowId>, pub level: AlertLevel, pub title: TextRef, pub message: TextRef, pub buttons: AlertButtons, pub person_only: bool }
pub struct NotificationRequest { pub title: TextRef, pub body: TextRef, pub group: Option<TextRef>, pub actions: NotificationActions }
pub enum SystemUiAnswer { MenuRowChosen { request: RequestId, row: MenuRowId }, MenuDismissed { request: RequestId }, AlertAnswered { request: RequestId, button: u8 }, FilesChosen { request: RequestId }, FileDialogCancelled { request: RequestId }, NotificationActivated { request: RequestId, action: Option<u8> }, NotificationRefused { request: RequestId, reason: RefusalReason } }
pub trait ShellBackend: Send { /* cold calls, main thread only; one per platform and per console kit */ }
```

Chaque réponse du système (`SystemUiAnswer`) s'écrit comme un enregistrement dans **l'anneau de l'interface du fil principal** (demande 1 de `interface-de-jeu.md`), les chemins et textes dans son anneau de texte : l'interface les lit comme une touche, rien n'est traité sur le fil principal. `TextRef`, `AlertButtons`, `NotificationActions`, `MenuRowId` sont des valeurs bornées (réglages au point 7), jamais un type de l'interface.

**14.2 Plusieurs fenêtres (point 1 de la demande).** Une fenêtre se crée toujours par `window.create` (§3.7), qui gagne trois arguments : `role` (`WindowRole`), `key` (un nom stable donné par celui qui crée, par exemple `editor.main`, `editor.settings`, qui sert à retrouver sa place, ci-dessous) et `header` (`own` par défaut pour les rôles `Main`, `Editor`, `Dialog` de l'hôte « éditeur » ; `system` pour l'hôte « jeu », qui garde le cadre du système). Chaque fenêtre garde sa surface, son fil de présentation et son étage de sortie (§3.7, §3.16) ; **une seule carte graphique ouverte pour toutes** (l'appareil de `gpu.md`, une surface par fenêtre par `create_surface`) : l'aperçu ouvrait un appareil Metal par fenêtre (inventaire, H6), ce que ce design n'a jamais permis ; l'essai `every_window_shares_one_device` le garde.

| Lien | Windows | macOS | Linux X11 | Linux Wayland |
|------|---------|-------|-----------|---------------|
| fenêtre d'éditeur (réglages, fenêtre flottante, panneau détaché) | fenêtre propriétaire de la principale (`with_owner_window`, DS2, sûr) : au-dessus d'elle, réduite avec elle ; hors de la barre des tâches par défaut (`window.editor.taskbar`) | fenêtre ordinaire au niveau normal, inscrite au menu « Fenêtre » du système ; aucune fenêtre fille du système (une fille suivrait chaque déplacement de la principale, ce qu'un panneau détaché ne veut pas) | `WM_TRANSIENT_FOR` vers la principale, posé par `x11rb` (DS14) sur l'identifiant de la fenêtre, un entier, **sans `unsafe`**, par une connexion X11 à nous | aucune parenté : winit ne l'expose pas (DS17) ; `xdg_toplevel.set_parent` reste hors de portée (point 4) ; dit par `window.status` |
| dialogue modal (confirmation, choix) | fenêtre propriétaire **et propriétaire désactivée** tant qu'il est ouvert (un appel de la frontière, FW13) : le système refuse le clic et fait clignoter le dialogue, comme il le fait pour ses boîtes | **une feuille** de la fenêtre parente (FA6) : le comportement modal d'une fenêtre sur macOS, qui ne bloque que sa parente ; notre en-tête et notre contenu dedans | `WM_TRANSIENT_FOR` et l'état `_NET_WM_STATE_MODAL` (x11rb) ; le gestionnaire de fenêtres la tient devant | modalité tenue par notre porte d'interface seulement : la parente refuse ses entrées et le montre (son en-tête grisé), le compositeur ne le sait pas ; dit |
| ce qui reste utilisable | toutes les fenêtres hors de la chaîne de la parente ; le moteur tourne (point 6) | idem ; le menu de l'application reste actif, ses rangées qui visent la parente grisées par l'interface | idem | idem |
| barre des tâches, Dock | principale : oui ; éditeur : réglage ; dialogue, surgissante, bulle : jamais | toutes les fenêtres régulières au menu « Fenêtre » ; surgissantes et bulles jamais | `_NET_WM_STATE_SKIP_TASKBAR` sur surgissantes et dialogues (x11rb) | selon le compositeur |

**Quand l'application se ferme** (INV-16) : quand la dernière fenêtre de rôle `Main` ou `Editor` se ferme et que `window.close_policy` le dit ; surgissantes, bulles et dialogues ne comptent jamais.

**La place de chaque fenêtre, gardée d'une session à l'autre** (EX-22, EDT-F25, CL-19, Q-22). À **chaque** fin de déplacement, de redimensionnement, d'agrandissement ou de changement d'écran (pas seulement sur un changement d'onglet comme dans le moteur étudié), après `window.placement.save_delay_ms` sans nouvel avis, le module écrit la place de la fenêtre dans un **réglage à clé de portée `user`**, `window.placement[<key>]` (par `setting.user.set`, donc gardé par le registre de `reglages.md`, aucune écriture de fichier à nous) : l'écran par son **identité** (`DisplayKey` : le nom que le système donne à l'écran, sa taille native et son numéro de série quand il se lit ; jamais seulement des coordonnées), la position et la taille **en points de cet écran** (indépendantes de son échelle), agrandie ou non (et la taille d'avant), plein écran ou non. À la création d'une fenêtre qui porte une `key`, la place est relue : si l'écran nommé est branché, elle y revient ; sinon, sur l'écran de la fenêtre principale, ramenée dans sa zone de travail, sa taille bornée à cette zone ; sous Wayland, seule la taille revient (aucune position, DS16), dit. Coût : une écriture de réglage par geste fini, rien pendant le geste, rien au repos. Essais `placement_saved_after_a_plain_move`, `placement_returns_to_the_named_display`, `placement_unplugged_display_falls_back`.

**14.3 L'en-tête à nous (point 2 de la demande).** Chaque fenêtre de rôle `Main`, `Editor` ou `Dialog` de l'éditeur est une fenêtre du système **sans bande de titre du système** ; son en-tête est dessiné par l'interface. **Le système apprend la zone sous le pointeur** par une carte que l'interface publie : `HeaderMapWriter::publish` (une liste bornée de rectangles en pixels de la fenêtre, chacun d'un genre : `Drag`, `Minimize`, `Maximize`, `Close`, `Client`), écrite dans une **case double à génération** (deux places, un mot atomique qui dit la place lisible ; l'écrivain remplit l'autre puis bascule), lue par le fil principal **sans attente, sans verrou, sans allocation** au moment du test de zone ; publiée par l'interface à chaque mise en page qui la change, jamais par image. Une carte plus longue que `window.header.zones_max` est refusée (`window.header_map_full`) et la précédente reste. Un point hors de toute zone est `Client`.

| | Windows | macOS | Linux X11 | Linux Wayland |
|---|---|---|---|---|
| la fenêtre | winit sans décorations, puis la frontière (**FW10**) pose sa propre procédure de fenêtre par-dessus celle de winit (une sous-classe, comme le fait `muda`) : elle retire le cadre par `WM_NCCALCSIZE` en gardant la bordure de redimensionnement du système (et la marge que le système ajoute à une fenêtre agrandie : le piège CL-17 du moteur étudié est tenu ici, dans une seule fonction de la frontière) ; ombre et coins arrondis du système (`with_undecorated_shadow`, `with_corner_preference`, DS2, sûrs) | winit : barre de titre transparente, titre caché, contenu sous la barre (DS3, sûrs) | winit sans décorations du gestionnaire | winit sans décorations : aucune décoration du serveur n'existe sous GNOME de toute façon |
| les boutons (fermer, réduire, agrandir) | **dessinés par l'interface, déclarés au système** : un bouton dessiné par le gestionnaire de fenêtres ne se voit qu'à travers des pixels transparents (DS8), et notre image est opaque ; la frontière répond `HTMINBUTTON`, `HTMAXBUTTON`, `HTCLOSE` sur leurs zones : **le menu d'ancrage de Windows 11 au survol d'« agrandir » vient** (DS7), ce que le moteur étudié manque (EDT-F18) ; leur dessin suit les glyphes et les tailles que le système publie (sa police d'icônes, ses mesures de barre de titre lues par la frontière, FW15), pas l'apparence de l'éditeur web, pour qu'ils soient ceux de Windows (question 12) | **ceux du système**, dessinés par lui dans notre en-tête ; leur place (le décalage vertical pour les centrer dans notre en-tête de `ui.metric.*.title_bar`) se pose par la frontière (**FA5**) ; leur rectangle est publié (`window.get`, champ `system_buttons_px`) pour que la mise en page les évite | **aucun bouton du système sans le cadre du gestionnaire** : dessinés par l'interface (question 12), dans l'ordre et la présence que règle le bureau (la clé de disposition des boutons de GNOME lue par le portail de réglages, `ashpd`, DS13, `[à vérifier]` pour KDE et les autres) | idem X11 |
| tirer l'en-tête | réponse `HTCAPTION` : le système déplace, ancre aux bords, garde le double clic et le menu de la fenêtre (Alt + Espace) | au clic dans une zone `Drag`, `drag_window` (DS1, sûr) ; aucun réglage « déplaçable » posé à chaque mouvement (EDT-F19) : le clic déclenche lui-même | demande au gestionnaire (`_NET_WM_MOVERESIZE`, par x11rb, sûr) ; `drag_window` de winit en repli | `drag_window` (`xdg_toplevel.move`, DS1, DS16) |
| redimensionner | bords du système (réponse `HTLEFT`…`HTBOTTOMRIGHT` sur la bordure, largeur lue du système) | bords du système | `_NET_WM_MOVERESIZE` sur une bande de `window.header.resize_border_pt` | `drag_resize_window` (`xdg_toplevel.resize`) sur la même bande |
| double clic sur l'en-tête | le système (réponse `HTCAPTION`) | **la préférence du système** (« agrandir » ou « réduire » au double clic, lue dans les préférences de l'utilisateur par `objc2-foundation`, sûr) | `window.header.double_click` (`system` : agrandir, la règle commune des gestionnaires `[à vérifier]`) | idem X11 |
| clic droit sur l'en-tête | le menu de la fenêtre du système (réponse `HTCAPTION` ; `show_window_menu` de winit, DS1, pour l'ouvrir aussi au clavier) | rien (le système n'en a pas) | le menu de fenêtre du gestionnaire (`_GTK_SHOW_WINDOW_MENU` par x11rb, `[à vérifier]` hors de GNOME) | `xdg_toplevel.show_window_menu` existe (DS16) mais winit ne l'expose pas (DS1) : **aucun menu** jusqu'à ce que winit l'offre, dit (`window.status`, capacité `[window_menu]`) |
| zones que le système doit connaître | `Drag`, les trois boutons, les bords (une carte par fenêtre) | `Drag` (lue par notre code au clic), le rectangle des boutons du système | `Drag`, bords | `Drag`, bords |
| bords et menus ouverts (CL-15) | pendant qu'une surgissante est ouverte, les bords répondent `Client` | — | idem | idem |

Essais : `header_map_read_never_waits` (le lecteur et l'écrivain sur deux fils, 10⁶ bascules), `window_header_drags_and_keeps_system_buttons` par plateforme (la demande de la conformité), `snap_menu_hit_is_the_maximize_button` (Windows, CI de Windows), `double_click_follows_the_system_preference` (macOS). **Linux, où le système ne donne aucun bouton sans son cadre** : les voies sont (a) nos boutons dessinés, déclarés au gestionnaire par les demandes ci-dessus, (b) garder la barre de titre du gestionnaire là où il en donne une (X11, KDE sous Wayland) et notre en-tête dessous, contre DEC-275, (c) une barre de titre d'une boîte à outils (GTK) qui n'existe pas avec winit : **question 12 du §13.4**.

**14.4 Le menu de l'application (point 3 de la demande ; DEC-272 ; demande 23 de `interface-de-jeu.md`, acceptée).** Le pont reçoit des rangées résolues (`NativeMenuRows`, demande 23) et les donne au système. **macOS** : la barre de menus du système, par `muda` (`init_for_nsapp`, sûr), menus de l'application, « Fenêtre » et « Aide » aux places attendues : rien ne change avec notre en-tête. **Windows** : la barre de menus native d'une fenêtre vit dans le cadre du système, **sous la bande de titre** ; une fois cette bande remplacée par notre en-tête (point 14.3), elle n'a plus de place native sous lui (le cadre retiré par `WM_NCCALCSIZE` l'emporte avec lui ; la garder ne la mettrait qu'**au-dessus** de notre en-tête). **Linux** : aucune barre de menus sans boîte à outils ; le menu global du bureau (par D-Bus, `zbus`, sûr) n'existe que sur certains bureaux (KDE Plasma ; pas GNOME) `[à vérifier]`. Les voies pour Windows et Linux : (a) les titres des menus (Fichier, Édition…) dessinés dans notre en-tête comme dans l'éditeur web, chacun ouvrant **le menu surgissant du système** sous lui (le même appel que le menu du clic droit, point 14.6 ; sous Linux, notre menu dans une surface sans bordure, faute de menu du système), la navigation au clavier entre menus (Alt, flèches) refaite par l'interface ; (b) un seul bouton de menu dans l'en-tête qui ouvre le menu du système avec tous les menus en sous-menus ; (c) la barre native de Windows au-dessus de notre en-tête, le menu global sous KDE et rien ailleurs. **Question 13 du §13.4.** Tant qu'elle n'est pas tranchée, le lot du menu (`systeme-menu-application`) ne code que macOS.

**14.5 Les surfaces sans bordure (point 4 de la demande ; ligne 2 de DEC-275 : listes déroulantes, sélecteur de couleur à notre style, palette, choix d'un asset).** Une surface sans bordure est une **fenêtre du système** de rôle `Popup { opener }` ; elle peut dépasser de la fenêtre qui l'ouvre et passer sur un autre écran.

- **Le clavier reste à la fenêtre qui l'ouvre.** La surgissante **ne prend jamais le focus du clavier** : Windows, fenêtre propriétaire, hors de la barre des tâches (DS2), montrée sans activation (`with_active(false)`), et la frontière refuse l'activation au clic (`WM_MOUSEACTIVATE` → « ne pas activer », dans la même sous-classe que l'en-tête, FW10) ; X11, fenêtre hors du gestionnaire (`with_override_redirect`) typée `DropdownMenu`, `PopupMenu` ou `Tooltip` (DS4) : le gestionnaire ne lui donne jamais le focus ; macOS, fenêtre sans bordure au niveau des menus, que la frontière empêche de devenir fenêtre clé **si** la classe de fenêtre de winit le permet (`[à vérifier]` par le lot `apple-pont-L2` : winit peut répondre « oui » pour toute fenêtre sans bordure) ; **sinon**, la règle commune ci-dessous tient quand même. **Comment elle reçoit les touches** : elles arrivent à la fenêtre qui a le focus (l'ouvreuse), et l'interface les route à la surgissante du haut de sa pile (la pile est à elle, par fenêtre) ; Échap, flèches, Entrée, saisie de recherche d'une palette passent ainsi sans focus. **La règle commune** : un passage du focus de l'ouvreuse vers une surgissante de sa propre chaîne (ou l'inverse) n'est pas une perte de focus ; l'en-tête de l'ouvreuse garde alors son aspect actif (c'est notre dessin ; seuls les boutons du système de macOS se griseraient, dit).
- **Elle se ferme** sur : Échap ; un clic hors de la chaîne dans une de nos fenêtres (nous le voyons) ; **la perte d'activation de l'application** (un clic dans une autre application ou sur le bureau) ; la perte du focus de l'ouvreuse vers une fenêtre hors de la chaîne ; la molette hors de la chaîne (`window.popup.close_on_outside_wheel`) ; le déplacement, le redimensionnement, la réduction ou la fermeture de l'ouvreuse ; l'ouverture d'une alerte ou d'une boîte du système (INV-15). Aucune capture du pointeur hors de l'application : c'est la perte d'activation qui fait le travail, ce que le système dit sur toutes les plateformes. Sous Wayland, la surgissante du système le fait d'elle-même (`popup_done`, DS16).
- **Placement** (EX-19, EX-23, Q-25). L'ancre est un rectangle en pixels de l'ouvreuse (le contrôle, ou le point du clic). Le module la porte en coordonnées du bureau, choisit **l'écran qui contient le centre de l'ancre**, lit **sa zone de travail** (hors barre des tâches, Dock, panneaux : Windows par la frontière, FW14 ; macOS par le cadre visible de l'écran, `objc2-app-kit`, sûr, A1 ; X11 par `_NET_WORKAREA`, x11rb), pose la surgissante du côté demandé, **bascule** de côté si elle déborde, puis la **glisse** pour rester entière dans la zone ; sa taille est bornée par `window.popup.max_height_permille` de cette zone ; l'échelle employée est **celle de l'écran de destination** (une liste qui passe sur un écran 2× s'y dessine à 2×). Le résultat (`PopupPlaced` : rectangle, côté, écran) est rendu à l'interface, qui y adapte sa flèche ou son ordre. Essais `popup_flips_at_the_work_area_edge`, `popup_takes_the_scale_of_its_display`.
- **Wayland, qui refuse le placement absolu** (EX-26, CL-20, EDT-F27, Q-21). La voie propre est la surgissante du système (`xdg_popup`, DS16) : placée par rapport à sa parente, basculée et glissée par le compositeur. Mais elle exige l'objet de surface de la parente, que **winit garde pour lui** et n'expose pas, et winit n'offre aucune surgissante (DS17). Les voies : (a) l'éditeur s'ouvre sous Linux **par XWayland** quand le bureau est Wayland (winit sait forcer X11), où tout ce qui précède vaut, au prix d'une image moins nette sur un écran à échelle fractionnaire ; un jeu garde Wayland ; (b) une crate-frontière Wayland à nous, qui ouvre sa propre connexion au même serveur à partir de la poignée de winit (un appel `unsafe`), y crée des sous-surfaces de la parente et lit elle-même le pointeur sur elles : placement relatif seulement, sans bascule par le compositeur, sans fermeture au clic dehors par le système ; (c) attendre que winit offre les surgissantes : d'ici là, sous Wayland natif, une liste, un sélecteur ou une palette ne s'ouvre pas (capacité `[popup]` bloquée et dite), puisque DEC-275 interdit de la remplacer par un dessin flottant dans la fenêtre. **Question 16 du §13.4** ; réglage `window.linux_backend`.
- **Une surface réemployée, jamais créée à chaque ouverture** (EDT-F21, Q-18). Le module garde par fenêtre ouvreuse une **réserve** de `window.popup.pool` surgissantes créées à la première ouverture (ou à l'avance, `window.popup.prewarm`), **cachées**, leur sortie en pause : une surgissante cachée n'a aucune image due, aucune présentation, aucun réveil (D16, §3.12) ; à l'ouverture suivante, elle est replacée, redimensionnée (sa chaîne d'images recréée hors de l'image si la taille change, jamais d'attente de la carte, §3.7) et montrée. Au-delà de la réserve, une surgissante neuve se crée (comptée, `popup_created_beyond_pool`) et se détruit à sa fermeture. Ce qu'une surgissante en réserve tient : une fenêtre cachée, une surface (ses images, à la taille de la dernière ouverture), un fil de présentation endormi, une case de la table des fenêtres (`window.max`, qui compte les surgissantes : son défaut de 16 reste juste avec la réserve par défaut de deux par fenêtre ouvreuse, à relever par `window.status` sinon). Sous Wayland, une fenêtre ne se cache pas (DS1) : la réserve y vaut zéro, dit. **Mesure** : B11 `bench/surgissantes` (neuf, `systeme-surgissantes`), le temps de la demande d'ouverture à la première image présentée, réserve chaude contre création, par plateforme ; seuil proposé : réserve chaude sous une période d'écran à la cadence lue ; non mesuré.
- **Une bulle** (si la question 14 retient les nôtres) est une surgissante de rôle `Tip` qui **laisse passer le pointeur** (`set_cursor_hittest(false)`, DS1, sûr ; X11 genre `Tooltip`), réemployée de même (une par écran au plus).
- **Transparence.** Coins arrondis et ombre viennent **du système** là où il les donne à une fenêtre opaque (Windows 11, DS2 ; macOS, ombre de la fenêtre) ; ailleurs, coins droits, dit. Une surface à fond transparent n'est demandée à `gpu.md` que pour ce qui ne peut pas être opaque (point 14.13).

**14.6 Les surfaces que le système sait faire (point 5 de la demande ; ligne 1 de DEC-275).**

| Surface | Windows | macOS | Linux X11 et Wayland | Repli, dit |
|---------|---------|-------|----------------------|-----------|
| **menu du clic droit**, menu sous un bouton | menu surgissant du système, par `muda` (`show_context_menu_for_hwnd`, un appel `unsafe`, FW11), les rangées résolues (`NativeMenuRows`, la même définition que la barre de menus) | menu du système ouvert en un point, par `muda` (`show_context_menu_for_nsview`, `unsafe`, FA7) | **aucun menu du système sans boîte à outils** (`muda` n'en ouvre qu'avec une fenêtre GTK, DS5) : notre menu dans une surgissante (14.5), à notre style | capacité `[context_menu]` : `system` ou `own`, lue par `window.status` ; le choix d'une rangée arrive toujours comme `MenuRowChosen` |
| **alerte** (information, avertissement, confirmation) | la boîte de message du système, par `rfd` (sûr), **sur le fil `t3dd-os-dialog`** (point 14.7), la fenêtre parente donnée ; boutons aux libellés du système (Oui, Non, Annuler, dans la langue du système) ; des libellés à nous exigent la boîte de tâche (`common-controls-v6`, DS6), donc un manifeste de l'exécutable : demande au point 14.13 | **une feuille** de la fenêtre parente, par `rfd` (sûr, DS6) ; sans parente, aucune alerte modale de l'application (elle bloquerait le fil principal) : la fenêtre principale sert de parente | **aucune alerte du système** : notre dialogue (rôle `Dialog`, notre en-tête, modal pour sa parente, 14.2) ; `zenity` si `window.alert.linux = zenity` | jamais rien de dessiné dans la fenêtre parente |
| **boîtes « ouvrir / enregistrer / choisir un dossier »** (demande 24, acceptée) | la boîte commune du système, par `rfd` (sûr), sur `t3dd-os-dialog` | feuille de la fenêtre, par `rfd` (sûr), servie par la boucle du fil principal sans la bloquer | **le portail du bureau** par `ashpd` (sûr, DS13), sans `libdbus` ; sans portail, `zenity` lancé comme programme et attendu sans blocage ; sans les deux, capacité `[file_dialog]` bloquée et dite | les chemins dans l'anneau de texte de l'interface (`FilesChosen`) |
| **notification** (une longue tâche finie, un avertissement quand l'éditeur est derrière) | une notification du système par les projections WinRT de `windows` (sûres), sous un identifiant d'application inscrit au registre de l'utilisateur par `windows-registry` (sûr, DS15) à la première demande ; clic reçu par l'événement de la notification tant que l'éditeur tourne (DS9) | le centre de notifications par `objc2-user-notifications` 0.3.2 (sûr pour l'envoi, DS11) ; **exige une application empaquetée avec un identifiant** (DS10) ; l'autorisation est demandée à la personne la première fois ; le délégué (montrer quand l'éditeur est devant, recevoir le clic) est dans la frontière (FA8) | le service de notifications du bureau par D-Bus (`zbus`, sûr), ou le portail de notification sous un bac à sable (`ashpd`) | **jamais une fausse notification dessinée** : refusée (pas de paquet, autorisation refusée, aucun service), elle se dit (`NotificationRefused` avec sa raison, `window.notification.status`), et l'interface la range dans sa ligne d'état et son journal, pas dans une surface flottante ; question 15 du §13.4 |
| **bulle d'aide** | contrôle de bulles du système, texte seul (FW12) | bulle d'une vue, texte seul (FA9) | aucune hors boîte à outils | question 14 du §13.4 : celles du système (texte seul, et rien sous Linux), ou les nôtres dans une surgissante qui laisse passer le pointeur (14.5) |
| **glisser-déposer avec le bureau** | dépôt reçu par winit (cible du système, active par défaut, DS2 ; demande 4, acceptée) ; **glisser vers le bureau** par `drag` (sûr, DS12) | dépôt par winit ; glisser vers le bureau par `drag` (sûr) | X11 : dépôt par winit ; glisser vers le bureau par le protocole XDND en x11rb (sûr, à écrire) ; Wayland : dépôt `[à vérifier]` dans winit 0.30, glisser vers le bureau hors de portée (l'appareil de données est à winit) | capacité `[os_drag]` dite par plateforme ; le glisser **entre nos fenêtres** passe par le glisser du système là où il existe (Windows, macOS), pour avoir son image et son curseur (EDT-F31), sinon par la porte de l'interface |
| **presse-papiers** | `arboard` (sûr), texte et images, comme `interface-de-jeu.md` le tient déjà (§13.1 de ce design : écart déclaré, inchangé) ; un format du moteur (un nœud copié) inscrit au système comme type à nous `[à vérifier]` dans `arboard` : sinon, demande au point 14.13 | idem | idem | — |
| **échelle par écran** | conscience par écran fournie par winit, `ScaleFactorChanged` par fenêtre (une échelle par fenêtre à la fois : la règle du système, l'écran qui en porte la plus grande part) | idem (chaque moitié composée par le système) | X11 : l'échelle de winit ; Wayland : échelle fractionnaire du compositeur, **jamais arrondie** au demi-pas (EDT-F29) | une surgissante prend l'échelle de son écran (14.5) |

**Les feuilles et les alertes ferment les surgissantes** (INV-15) ; **une alerte qui porte `person_only`** (une confirmation d'action qui fait perdre le travail, DEC-274 ; `commandes.md` §3.9.2) ne se répond que par l'entrée réelle d'une personne : `window.alert.set` la refuse (`window.alert_person_only`). Essai `person_only_alert_refuses_a_command_answer`.

**Consoles** : une seule surface, aucune fenêtre du système ; alertes et notifications par l'interface du kit là où la console en a une (`ShellBackend` du kit), les surgissantes dessinées par l'interface (le chemin du jeu, que DEC-275 ne vise pas) ; chaque capacité absente est **bloquée par son nom et dite**, jamais retirée. **Téléphones et tablettes** (iOS, iPadOS, Android) : une surface par scène ; menu contextuel, alerte, notification et sélecteur de documents du système existent et sont écrits (UIKit par `t3dd_apple_bridge`, Android par `t3dd_android_bridge`), bloqués jusqu'au lot mobile de P3b qui les code ; les surgissantes y restent des dessins de l'interface, faute de fenêtre du système par-dessus.

**14.7 Rien ne bloque une image (point 6 de la demande ; EDT-F24, EDT-F20, EX-21, Q-20).** Aucun appel du système de ce point n'attend sur un fil de l'image, du conducteur ou de la simulation ; une boîte ouverte **n'arrête ni la simulation ni le rendu d'aucune fenêtre** (le moteur étudié gelait le monde et servait l'interface par une boucle imbriquée).

| Surface | Ce qui attend | Ce qui continue |
|---------|---------------|-----------------|
| menu du système (Windows) | le fil principal entre dans la boucle de suivi du menu du système (`TrackPopupMenuEx`, par `muda`) ; cette boucle **distribue encore les messages** des fenêtres du fil, donc ceux de winit et le réveil de la file des demandes `[à vérifier]` par `win32-pont-L2` | le conducteur, la simulation, les fils de présentation (objet d'attente de DXGI : aucun besoin du fil principal) ; les autres fenêtres se dessinent |
| menu du système (macOS) | le fil principal est dans la boucle de suivi du menu, **en mode de suivi des événements** : les demandes de fenêtre et les prêts de surface attendent la fin du menu, comptés (`window.main_busy_ms`) | le lien d'affichage est posé dans les **modes communs** (§3.6, `gpu.md` §3.20 demande 2) : il continue de réveiller chaque fil de présentation, et chaque fenêtre de taille fixe présente sans le fil principal ; seul un redimensionnement attendrait (rien ne se redimensionne pendant un menu) |
| alerte et boîte de fichiers (Windows) | **le fil `t3dd-os-dialog`**, créé à la demande (`spawn_dedicated`, rôle `Service`, `CoreOccupancy::Sleeping`, classe `window.os_dialog_class`), qui fait l'appel bloquant de `rfd` avec la fenêtre parente, puis écrit la réponse et finit ; une boîte à la fois par parente, les autres en file (bornée, `window.os_dialog.queue`) ; ce fil n'est pas celui de `rfd` (sa forme asynchrone créerait un fil par boîte hors de l'ordonnanceur, DS6) | le fil principal et tout le reste ; la parente est désactivée par le système, les autres fenêtres vivent ; que Windows lie les files d'entrée des deux fils pendant la boîte est `[à vérifier]` (sans effet sur l'image : aucun fil de l'image ne lit cette file) |
| alerte et boîte de fichiers (macOS) | rien : une **feuille** est servie par la boucle du fil principal sans la bloquer (DS6) ; `rfd` rend un futur, réveillé par le réveil de la boucle (`EventLoopProxy`), sondé une fois par réveil, aucun exécuteur de plus | tout |
| boîte de fichiers, notification (Linux) | rien : D-Bus par `zbus`, sans attente sur un fil à nous ; `zbus` garde **un fil à lui** pour sa connexion, créé à la première demande : un écart à la règle « les bibliothèques tierces utilisent l'ordonnanceur », déclaré comme ceux de gilrs (§3.6, §13.1), compté par `task.thread.list` | tout |
| notification (Windows, macOS) | rien : envoi et réponse asynchrones | tout |

Essais `modal_alert_keeps_the_simulation_running` (des pas comptés pendant qu'une alerte simulée est ouverte, aucun en moins), `context_menu_keeps_presenting` (macOS : des images présentées pendant un menu ouvert par l'essai), `resize_handler_never_waits_for_a_vertical_blank` (EDT-F20 : la procédure de fenêtre ne dort jamais).

**14.8 Les règles 3 et 4 (point 7 de la demande).** Classes d'effet et verbes de la liste fermée du §9.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements |
|---------------------|-----------|----------|-------|:---:|------------|
| `window.create` (complétée) | + `role`, `key?`, `header?`, `owner?` | inchangé ; refus `window.role_refused` (un rôle sans son ouvreuse) | `control` | non | `window.created` |
| `window.set` (complétée) | + `header`, `owner`, `modal_for` | inchangé | `control` | oui, comme au §9 (amendement 13) | `window.changed` |
| `window.header.get` | `id` | la carte des zones publiée, sa génération, le rectangle des boutons du système, la capacité `[window_menu]` | `observe` | non | — |
| `window.header.set` | `id`, `zones` | la carte acceptée, ou `window.header_map_full` ; la carte d'avant | `control` | oui : `undone_by = "window.header.set"` (la carte d'avant rendue) | — |
| `window.popup.create` | `opener`, `anchor_px`, `prefer`, `min_width_px`, `size_px`, `kind` (`list`, `tip`) | `PopupPlaced`, venue de la réserve ou neuve | `control` | non | `window.popup.opened` |
| `window.popup.set` | `id`, `anchor_px?`, `size_px?` | le placement neuf | `control` | non (l'ancien placement est rendu) | `window.popup.moved` |
| `window.popup.destroy` | `id` | fermée (rendue à la réserve) ; sa cause | `control` | non : rien n'est perdu, `window.popup.create` la rouvre | `window.popup.closed` (cause : Échap, clic dehors, perte d'activation, molette, commande) |
| `window.popup.list` | `opener?` | surgissantes ouvertes et en réserve, leur taille, leur écran | `observe` | non | — |
| `window.context_menu.create` | `window`, `at_px`, `rows` (rangées résolues) | identifiant de la demande ; chemin pris (`system` ou `own`) | `control` | non | `window.context_menu.chosen`, `window.context_menu.dismissed` |
| `window.context_menu.destroy` | `request` | fermé | `control` | non | `window.context_menu.dismissed` |
| `window.alert.create` | `parent?`, `level`, `title`, `message`, `buttons`, `default`, `cancel`, `person_only` | identifiant ; chemin pris (feuille, boîte du système, notre dialogue, `zenity`) | `control` | non | `window.alert.answered` |
| `window.alert.wait` | `request`, `timeout_ms` | le bouton choisi, ou `pending` | `observe` | non | — |
| `window.alert.set` | `request`, `button` | répondue ; refus `window.alert_person_only` (DEC-274) | `control` | non (répondre comme une personne, hors `person_only`) | `window.alert.answered` |
| `window.alert.destroy` | `request` | fermée, réponse « annuler » | `control` | non | `window.alert.answered` |
| `window.file_dialog.create` | `kind`, `parent?`, `title`, `filters`, `start_dir?`, `name?` | identifiant ; chemin pris (boîte du système, portail, `zenity`) ou `blocked` et sa raison | `control` | non (la boîte ne fait que choisir ; l'écriture est à la commande qui suit) | `window.file_dialog.answered` |
| `window.file_dialog.wait` | `request`, `timeout_ms` | les chemins, `cancelled`, ou `pending` | `observe` | non | — |
| `window.notification.create` | `title`, `body`, `group?`, `actions?` | identifiant, ou `refused` et sa raison (jamais un repli dessiné) | `external` (sort de l'application) | non | `window.notification.activated`, `window.notification.dismissed`, `window.notification.refused` |
| `window.notification.destroy` | `request` ou `group` | retirée du centre de notifications | `external` | non (une notification retirée ne garde rien) | — |
| `window.notification.status` | — | chemin, service présent, paquet et identifiant, autorisation (`granted`, `denied`, `not_asked`), raison d'un refus | `observe` | non | — |
| `window.placement.list` | `key?` | places gardées (écran, rectangle en points, agrandie, plein écran) | `observe` | non | — |
| `window.placement.clear` | `key?` | effacées ; la valeur d'avant rendue | `persist` | **oui** : `undone_by = "window.placement.set"` avec ce que rend le résultat | — |
| `window.placement.set` | `key`, `display`, `rect_pt`, `maximized`, `fullscreen` | écrite (portée `user`) ; appliquée à la fenêtre ouverte de cette clé | `persist` | oui : la valeur d'avant rendue, `undone_by = "window.placement.set"` | `window.moved` |
| `window.os_drag.create` | `window`, `payload` (chemins ou texte), `image?` | glisser commencé, ou `blocked` | `control` | non | `window.os_drag.ended` (cible, effet) |

`window.status` gagne les capacités `[header]`, `[window_menu]`, `[context_menu]`, `[alert]`, `[file_dialog]`, `[notification]`, `[tooltip]`, `[os_drag]`, `[popup]` (chacune : chemin pris, ou bloquée et sa raison), la réserve de surgissantes et `window.main_busy_ms`.

**Réglages** (tous déclarés, avec défaut et provenance ; aucun nombre en dur ; EX-24, EDT-F28) :

| Réglage | Type | Défaut et provenance | Bornes | Unité | Portée | Prise d'effet |
|---------|------|----------------------|--------|-------|--------|---------------|
| `window.header.zones_max` | entier | 32 ; `reasoning` : un en-tête porte trois boutons, une zone de tirage et quelques contrôles entre eux ; refus nommé au-delà | 4 à 256 | zones | global | rechargement (module) |
| `window.header.resize_border_pt` | entier | `auto` : la largeur lue du système (Windows) ; sinon 6 ; `to_measure` sous Linux (une bande plus étroite se rate à la souris, plus large mange le contenu) | 1 à 32 | points | utilisateur | immédiat |
| `window.header.double_click` | choix `system`, `maximize`, `minimize`, `none` | `system` ; `reasoning` : la préférence de la personne (EDT-F19) | — | — | utilisateur | immédiat |
| `window.editor.taskbar` | booléen | `false` ; `reasoning` : les fenêtres d'éditeur suivent la principale, comme les fenêtres d'outils des applications de bureau | — | — | utilisateur | fenêtre suivante |
| `window.placement.save_delay_ms` | entier | 500 ; `reasoning` : un geste à la souris envoie des dizaines d'avis ; une écriture par geste fini ; `to_measure` | 0 à 60 000 | ms | utilisateur | immédiat |
| `window.placement.restore` | booléen | `true` | — | — | utilisateur | fenêtre suivante |
| `window.popup.pool` | entier | 2 ; `reasoning` : une liste et son sous-menu ouverts ensemble ; `to_measure` par B11 | 0 à 16 | surgissantes par fenêtre ouvreuse | global | rechargement (module) |
| `window.popup.prewarm` | booléen | `false` pour l'hôte « jeu », `true` pour l'hôte « éditeur » ; `reasoning` : la première liste de l'éditeur sans attente | — | — | global | immédiat |
| `window.popup.max_height_permille` | entier | 1 000 ; `reasoning` : la zone de travail entière, ce que font les menus du système, le contenu défilant au-delà | 100 à 1 000 | ‰ de la zone de travail | utilisateur | immédiat |
| `window.popup.close_on_outside_wheel` | booléen | `true` ; `reasoning` : la molette hors de la liste vise le contenu, que la liste cache | — | — | utilisateur | immédiat |
| `window.os_dialog_class` | choix (classes de l'ordonnanceur) | `background` ; `reasoning` : le fil ne fait qu'attendre la personne | celles de l'ordonnanceur | — | global | rechargement (module) |
| `window.os_dialog.queue` | entier | 8 ; `reasoning` : quelques boîtes demandées pendant qu'une est ouverte ; refus `window.busy` au-delà | 1 à 256 | demandes | global | rechargement (module) |
| `window.alert.linux` | choix `own`, `zenity` | `own` ; `reasoning` : aucune alerte du système sous Linux ; `zenity` n'est pas présent partout | — | — | utilisateur | immédiat |
| `window.notification.enabled` | booléen | `true` | — | — | utilisateur | immédiat |
| `window.app_id` | texte | règle : l'identifiant du projet préfixé de l'éditeur ; `reasoning` : l'identité que Windows et macOS exigent pour une notification (DS9, DS10) | 1 à 128 caractères | — | projet | redémarrage (l'inscription se refait) |
| `window.tooltip.source` | choix `own`, `system` | selon la question 14 | — | — | utilisateur | immédiat |
| `window.app_menu.layout` | choix | selon la question 13 | — | — | utilisateur | redémarrage de la fenêtre |
| `window.linux_backend` | choix `auto`, `x11`, `wayland` | selon la question 16 (`auto` : X11 par XWayland pour l'hôte « éditeur », Wayland pour l'hôte « jeu ») | — | — | utilisateur | redémarrage (le serveur se choisit à la création de la boucle) |

Comptes de cet amendement : 18 réglages `window.*` neufs, 21 commandes neuves ou complétées, aucune constante neuve. La table des réglages du §9 et ses comptes se mettent à jour au lot qui déclare chacun (point 14.12).

**14.9 Les seize défauts, et ce qui fait mieux (point 8 de la demande).**

| # | S'applique ? | Réponse | Vérification |
|---|:---:|---|---|
| D1 | oui | aucune donnée de jeu ; fenêtres, demandes et surgissantes par identifiants générationnels (`WindowId`, `RequestId`) ; la carte d'en-tête est une case par fenêtre, d'infrastructure | lecture ciblée ; `window.stale_handle` sur une surgissante rendue |
| D2 | oui | une boîte ouverte n'arrête aucun fil du moteur ; les appels bloquants du système vont sur `t3dd-os-dialog` (Windows) ou sur la boucle du système (macOS) | `modal_alert_keeps_the_simulation_running` |
| D3 | oui | la présentation continue pendant un menu du système (lien dans les modes communs, objet d'attente de DXGI) | `context_menu_keeps_presenting` |
| D4 | oui | test de zone et lecture de la carte sans allocation ; ouvrir une surgissante de la réserve n'alloue rien à nous ; le choix d'une rangée de `muda` alloue une chaîne dans `muda` (un événement de personne, hors de toute boucle chaude, dit) | `header_map_read_never_waits` sous l'allocateur qui compte ; `popup_from_pool_allocates_nothing` |
| D5 | non | sans objet : aucune réflexion ; les commandes sont déclarées comme au §9 | — |
| D6 | oui | une surgissante emploie les pipelines déjà compilés de l'interface : rien ne se compile à l'ouverture | compteur de compilations de `gpu.md` à zéro pendant B11 |
| D7 | non | sans objet : ce design ne dessine pas l'interface (`interface-de-jeu.md`) | — |
| D8 | non | sans objet : une surface par fenêtre, la synchronisation est celle de `gpu.md` | — |
| D9 | non | sans objet | — |
| D10 | non | sans objet | — |
| D11 | oui | les surfaces du système vivent dans le processus de l'éditeur ; le jeu lancé (processus enfant) n'en ouvre aucune au nom de l'éditeur | lecture ciblée |
| D12 | non | sans objet | — |
| D13 | oui | aucune boîte de fichiers ne bloque une image (point 14.7) ; la place des fenêtres se lit au démarrage par le registre de réglages, sans lecture de fichier à nous | `file_dialog_never_blocks_the_main_loop` (macOS, Linux), lecture ciblée (Windows) |
| D14 | oui | une crate neuve, au choix, absente du jeu livré ; chaque dépendance sous la condition de sa plateforme ; `muda`, `rfd`, `zbus`, `drag` ne sont jamais compilés dans un jeu qui ne prend pas `system_ui` | `cargo build --timings` publié au premier lot ; `dev.crate_graph.check` |
| D15 | oui | test de zone servi depuis une case lue sans attente (aucune image de retard au clic sur l'en-tête) ; la procédure de fenêtre ne dort jamais pendant un redimensionnement (EDT-F20) | `resize_handler_never_waits_for_a_vertical_blank` ; B11 |
| D16 | oui | réserve cachée : aucune image, aucun réveil ; aucune lecture des écrans, des préférences ou des notifications au repos (sur avis seulement) ; place écrite seulement sur un geste fini | `hidden_pool_costs_no_wake` (réveils comptés dix secondes) ; C-5 |

**Les défauts de la spec** (`editeur.md` §17.9) : EDT-F18 (14.3 : les boutons déclarés au système, le menu d'ancrage de Windows 11, une seule fonction pour la marge d'une fenêtre agrandie ; le menu natif, 14.4) ; EDT-F19 (14.3 : une règle, « le clic dans une zone `Drag` déplace », sur tous les systèmes, le double clic de la préférence du système) ; EDT-F20 (14.7) ; EDT-F21 (14.5, la réserve) ; EDT-F22 (14.6 : les notifications du système, visibles quand l'éditeur est derrière) ; EDT-F23 (14.6 : les boîtes du système partout, le portail sous Linux au lieu d'une boîte à nous) ; EDT-F24 (14.7) ; EDT-F25 (14.2 : place écrite à chaque geste fini, écran par son identité) ; EDT-F26 (14.2, 14.5 : le genre de fenêtre X11 vient du rôle, posé une fois, jamais déduit de drapeaux) ; EDT-F27 (14.5, question 16) ; EDT-F28 (14.8 : chaque valeur est un réglage) ; EDT-F29 (14.6 : aucune échelle arrondie) ; EDT-F30 (14.6 : libellés du système, dans sa langue ; les nôtres, de la table des textes de l'interface) ; EDT-F31 (14.6 : glisser vers le bureau sous Windows et macOS, X11 à écrire) ; EDT-F32 (la règle « fenêtre du système ou dessin » est à `interface-de-jeu.md`, réglable par racine ; ce design offre les deux chemins). **Exigences** : EX-15 (14.3), EX-16 (14.3), EX-17 (14.4), EX-18 (`interface-de-jeu.md` ; demande du point 14.13), EX-19 (14.5), EX-20 (14.6), EX-21 (14.2, 14.7), EX-22 (14.2), EX-23 (14.5, 14.6), EX-24 (14.8), EX-25 (14.8), EX-26 (14.5, question 16). **Questions** : Q-16 (14.3, ce qui n'est pas atteignable : le menu de fenêtre de Wayland, les boutons du système sous Windows et Linux), Q-17 (14.4, question 13), Q-18 (14.5, B11), Q-19 (`interface-de-jeu.md` : en plein écran exclusif et en casque, une seule surface, donc le dessin de l'interface), Q-20 (14.7), Q-21 (14.5, question 16), Q-22 (14.2), Q-23 (14.6, question 15), Q-24 (14.6 : glisser vers le bureau oui là où le système l'offre ; retour du système pendant un glisser entre nos fenêtres sous Windows et macOS), Q-25 (14.6 : la règle du système, une échelle par fenêtre).

**Ce qui fait mieux que le moteur étudié, et par quelle mesure** : le menu d'ancrage de Windows 11 et le double clic selon la préférence de la personne (essais nommés au point 14.3) ; une liste ouverte depuis la réserve, sans créer de fenêtre (B11, temps jusqu'à la première image, réserve contre création) ; une boîte ouverte sans geler le monde (`modal_alert_keeps_the_simulation_running` : des pas sans perte) ; la place d'une fenêtre gardée après un simple déplacement et un arrêt brutal (`placement_survives_a_kill`, le processus tué après un déplacement puis relancé) ; des notifications vues quand l'éditeur est derrière (le moteur étudié n'en avait aucune du système). **C-10 et C-11** : l'amendement ne touche pas l'image d'un jeu ; pour l'éditeur, il garantit qu'aucune surface du système ne retire d'image (point 14.7), ce que B11 et `bench/pacing` montreront sur les fenêtres ouvertes pendant un menu.

**14.10 Les crates-frontière et l'`unsafe` (point 9 de la demande ; DEC-083, DEC-086).** Le design **propose** ; l'agent qui conduit inscrit, dossier fait. **Ce qui a été cherché le 2026-11-30** (requêtes sans nom de projet) : les pages de winit 0.30.13 (`Window` et les trois extensions de plateforme, DS1 à DS4) ; « muda ContextMenu show_context_menu_for_hwnd show_context_menu_for_nsview » et le source de `muda` (docs.rs, et 0.21.2 dans le cache) ; la fiche, les options et le source de `rfd` 0.18.0 (docs.rs, crates.io, cache) ; « Support snap layouts for desktop apps Windows 11 » ; « Custom Window Frame Using DWM » ; « unpackaged desktop app toast notification AppUserModelId registry » ; « UNUserNotificationCenter currentNotificationCenter crash bundleProxyForCurrentProcess command line tool » ; la fiche `UNUserNotificationCenter` d'`objc2-user-notifications` 0.3.2 ; la fiche de `drag` ; les fiches crates.io de `ashpd`, `zbus`, `x11rb`, `windows-registry`, `arboard`, `notify-rust`, `muda`, `rfd`, `drag`, `objc2-user-notifications` ; le protocole `xdg-shell` ; « winit xdg_popup popup window support wayland ».

| Appel au système | Voie sans `unsafe` dans notre code ? | Retenue | Pourquoi rien d'autre ne convient |
|------------------|--------------------------------------|---------|-----------------------------------|
| fenêtre sans barre de titre, boutons du système, déplacer (macOS) | **oui** : winit (DS3, DS1) | winit | — |
| place des boutons du système dans notre en-tête (macOS) | non : winit n'en offre aucun réglage ; atteindre la fenêtre d'AppKit depuis la poignée de winit est un pointeur brut | **FA5**, `t3dd_apple_bridge` | aucune crate n'offre la fenêtre d'AppKit d'une poignée de winit sans `unsafe` |
| déplacer, redimensionner, genre de fenêtre, parenté, modalité, zone de travail, menu de fenêtre (X11) | **oui** : winit et `x11rb` (DS4, DS14), une connexion à nous, les fenêtres nommées par leur identifiant (un entier) | `t3dd_system_ui`, sans frontière | — |
| déplacer, redimensionner (Wayland) | **oui** : winit (DS1) | winit | — |
| test de zone, retrait du cadre, refus d'activation d'une surgissante (Windows) | non : winit 0.30 n'offre aucun crochet sur `WM_NCCALCSIZE`, `WM_NCHITTEST`, `WM_MOUSEACTIVATE` (DS1, DS2) ; une sous-classe de fenêtre est un appel du système non sûr (`windows`, toutes les fonctions Win32 y sont `unsafe`) | **FW10**, `t3dd_win32_bridge` | la seule autre voie, la barre de titre de la pile d'applications de Windows (Windows App SDK), demande son moteur d'exécution et ses liaisons, sans crate sûre trouvée, pour une fenêtre que winit ne crée pas ainsi |
| menu ouvert en un point (Windows, macOS) | non : `muda` le marque `unsafe` des deux côtés (DS5) ; l'écrire nous-mêmes serait plus d'`unsafe` (`TrackPopupMenuEx`, `NSMenu`) | **FW11**, **FA7** : l'appel à `muda`, la poignée tenue vivante par la règle du §3.7 (fil principal, fenêtre ouverte) | aucune crate sûre trouvée ; `muda` réduit l'`unsafe` à la validité d'une poignée |
| barre de menus (Windows, si la question 13 la retient) | non : `init_for_hwnd` de `muda` est `unsafe` | FW11 | idem |
| barre de menus (macOS) | **oui** : `init_for_nsapp` est sûr | `muda`, dans `t3dd_system_ui` | — |
| menu global (Linux) | **oui** : D-Bus par `zbus` (DS13) | `t3dd_system_ui` | — |
| bulles du système (Windows, macOS ; si la question 14 les retient) | non : contrôle de bulles de Windows (`windows`, non sûr) ; propriétaire de bulles d'une vue d'AppKit (une classe à nous, `unsafe` dans `objc2`) | **FW12**, **FA9** | aucune crate trouvée |
| fenêtre propriétaire désactivée pendant un dialogue (Windows) | non : `EnableWindow` (`windows`, non sûr) ; winit ne l'offre pas | **FW13** | — |
| feuille d'un dialogue à nous, fenêtre au niveau des menus, refus de devenir fenêtre clé (macOS) | non : fenêtre d'AppKit atteinte depuis la poignée | **FA6** | — |
| zone de travail d'un écran (Windows) ; mesures de la barre de titre, police d'icônes, temps du double clic (Windows) | non : `GetMonitorInfoW`, `GetSystemMetricsForDpi` (`windows`, non sûrs) ; winit ne les donne pas | **FW14**, **FW15** | — |
| zone de travail, préférence du double clic (macOS) | **oui** : `objc2-app-kit` (A1, sûr) et `objc2-foundation` | `t3dd_system_ui` | — |
| alertes et boîtes de fichiers (Windows, macOS) | **oui** : `rfd` (DS6), sans ses options par défaut | `rfd` | — |
| boîtes de fichiers, réglages du bureau, notifications (Linux) | **oui** : `ashpd`, `zbus` (DS13) | `t3dd_system_ui` | `rfd` sous Linux charge `libdbus-1` (DS6), une bibliothèque du système de plus : écartée sous Linux |
| notifications (Windows) | **oui** : projections WinRT de `windows` (sûres) et `windows-registry` (DS15) | `t3dd_system_ui` | `notify-rust` ne sert pas Windows par cette voie ; elle sert Linux par D-Bus, ce que `zbus` fait directement |
| notifications (macOS) : envoi, autorisation | **oui** : `objc2-user-notifications` 0.3.2 (DS11) | `t3dd_system_ui` | `notify-rust` passe sous macOS par une crate qui compile de l'Objective-C (DS18) : un script de construction, refusé sans raison (DEC-094) |
| notifications (macOS) : délégué (devant, clic) ; contrôle du paquet avant le premier appel (sans paquet, une exception du système, DS10) | non pour le délégué (une classe qui réalise un protocole du système : `unsafe` dans `objc2`) ; **oui** pour le contrôle (l'identifiant du paquet principal, sûr) | **FA8** pour le délégué | — |
| glisser vers le bureau (Windows, macOS) | **oui** : `drag` (DS12) | `drag` | — |
| glisser vers le bureau (X11) | **oui** : XDND en `x11rb` | `t3dd_system_ui` | — |
| surgissantes sous Wayland natif (si la question 16 le retient) | non : une connexion ouverte depuis la poignée de winit est `unsafe` (`wayland-backend`) | une crate-frontière neuve, `t3dd_wayland_bridge`, **seulement si** la question 16 prend la voie (b) | aucune voie dans winit (DS17) |

**Les appels enveloppés, et ce qui les tient** (à verser dans l'annexe du §10 au lot de chaque frontière ; le gabarit des marques PW et PA y est suivi) :

| Marque | Surface sûre offerte | Ce qu'elle enveloppe | Invariant, et ce qui le tient |
|--------|----------------------|----------------------|-------------------------------|
| FW10 | `HeaderHook::install(window: &WindowKeepAlive, reader: HeaderMapReader, sink: HeaderSink) -> Result<HeaderHook, HookError>` ; sa destruction | la sous-classe de la fenêtre (pose et retrait), `WM_NCCALCSIZE`, `WM_NCHITTEST`, les messages du pointeur sur les boutons déclarés, `WM_MOUSEACTIVATE` pour une surgissante | la fenêtre vit tant que le crochet vit (`possession` : le crochet tient un porteur de la fenêtre, §3.7) ; posé et retiré sur le fil principal (`type` : pas `Send`) ; la procédure ne déroule jamais une panique (invariant 4 de l'annexe) ; retiré avant la destruction de la fenêtre (ordre du §3.7) |
| FW11 | `open_menu_at(window: &WindowKeepAlive, rows: &muda::Menu, at: PxPoint) -> MenuOutcome` ; `attach_menu_bar(window, menu)` (si la question 13 la retient) | les fonctions `unsafe` de `muda` (DS5) | poignée valide : la fenêtre tenue vivante pour la durée de l'appel (`possession`), fil principal (`type`) |
| FW12 | `SystemTips::new(window) -> SystemTips`, `set(rect, text)` | le contrôle de bulles du système (si la question 14 le retient) | une fin unique (invariant 1) ; le texte copié avant l'appel |
| FW13 | `OwnerLock::disable(owner: &WindowKeepAlive) -> OwnerLock` (réactive à sa destruction) | `EnableWindow` | réactivée exactement une fois, même sur un chemin d'erreur (`possession`) |
| FW14 | `work_area(display) -> PxRect` | `MonitorFromPoint`, `GetMonitorInfoW` | taille de la structure posée (frontière) |
| FW15 | `title_metrics(window) -> TitleMetrics` (hauteur, largeurs des boutons, bordure, temps du double clic, à l'échelle de la fenêtre) | `GetSystemMetricsForDpi`, `GetDoubleClickTime`, `GetDpiForWindow` | lectures sans état |
| FA5 | `place_system_buttons(window: &WindowKeepAlive, mtm, header_height_pt) -> PxRect` | la fenêtre d'AppKit tirée de la vue de winit ; les trois boutons standard, leur cadre | fil principal (`MainThreadMarker`) ; fenêtre tenue vivante ; refait à chaque changement de plein écran |
| FA6 | `present_as_sheet(parent, child, mtm)`, `end_sheet(...)` ; `set_popup_level(window, mtm)`, `refuse_key(window, mtm) -> Result<(), NotSupported>` | les fenêtres d'AppKit de deux fenêtres de winit ; la feuille, le niveau des menus | les deux fenêtres vivantes jusqu'à la fin de la feuille ; `refuse_key` rend `NotSupported` si la classe de winit l'interdit (lu par le lot) |
| FA7 | `open_menu_at(window, rows, at, mtm) -> MenuOutcome` | `show_context_menu_for_nsview` de `muda` | la vue de winit, tenue vivante ; fil principal |
| FA8 | `NotificationDelegate::install(mtm, sink) -> NotificationDelegate` ; sa destruction | une classe à nous qui réalise le délégué du centre de notifications | délégué retenu par nous tant qu'il est posé (la propriété du système est faible, DS11) ; retiré avant d'être lâché |
| FA9 | `SystemTips::new(view, mtm)`, `set(rect, text)` | un propriétaire de bulles de la vue (si la question 14 le retient) | idem FW12 |

**Où vit chaque appel** : dans les deux crates-frontière que ce design demande déjà (`t3dd_win32_bridge`, `t3dd_apple_bridge`, §10), dont **le périmètre s'élargit** des surfaces du système, dans des fichiers neufs (`src/shell/**`) que leurs lots possèdent ; **aucune crate-frontière neuve**, sauf `t3dd_wayland_bridge` si la question 16 prend la voie (b). Pourquoi dans ces crates : elles tiennent déjà la fenêtre de la plateforme (la fenêtre cachée de Windows, les observateurs d'AppKit) et leurs invariants de poignée ; une troisième crate par plateforme ferait sortir des poignées natives d'une frontière vers l'autre. **Justification écrite, en une phrase par marque** : FW10, sans elle aucun en-tête à nous sous Windows ne garde le déplacement, l'ancrage, le menu de la fenêtre ni le menu d'ancrage de Windows 11 ; FW11 et FA7, le menu du système en un point n'existe en Rust que derrière une fonction `unsafe` de `muda` ; FW12 et FA9, les bulles du système n'ont aucune liaison sûre ; FW13, la modalité que Windows montre lui-même n'a pas de voie sûre ; FW14 et FW15, winit ne donne ni la zone de travail ni les mesures de la barre de titre ; FA5 et FA6, winit ne donne pas la fenêtre d'AppKit ; FA8, le délégué est une classe qui réalise un protocole du système. **Ce que les voies sûres font moins bien** (07, « Une solution sans `unsafe` qui existe mais fait moins bien ») : sans FW10, un en-tête à nous sous Windows se déplacerait par `drag_window` (sûr) mais perdrait l'ancrage aux bords au double clic, le menu d'ancrage, Alt + Espace et les bords du système ; sans FW11 et FA7, le menu du clic droit serait le nôtre dans une surgissante (ligne 2), contre la ligne 1 de DEC-275.

**14.11 Les dépendances neuves (point 10 de la demande).** Licences contrôlées sur la fiche ; la chaîne entière se résout par `cargo deny` au premier lot de chacune (ce design ne lance pas Cargo).

| Dépendance | Version, source | Licence | Taille à télécharger (archive) | Déjà là ? | Options retenues |
|------------|-----------------|---------|-------------------------------|-----------|------------------|
| `muda` | 0.21.2 (clé `0.21` de la pile imposée, `04-stack-imposee.md`) ou 0.22.0 (2026-11-25), crates.io | Apache-2.0 OR MIT | 140 568 octets (0.21.2), 142 713 (0.22.0) | 0.21.2 **dans le cache** et dans le fichier de verrouillage de la branche de l'aperçu ; pas dans `Cargo.lock` de `develop` | sans options par défaut ; Windows et macOS seulement (jamais `gtk`) |
| `rfd` | 0.18.0 (pile imposée), crates.io | MIT | 64 282 octets | **dans le cache** ; pas dans `Cargo.lock` | `default-features = false` ; Windows et macOS seulement ; `common-controls-v6` seulement si la demande du manifeste aboutit (14.13) |
| `objc2-user-notifications` | 0.3.2, crates.io | Zlib OR Apache-2.0 OR MIT | 12 257 octets | **non** (0.2.2 seule dans le cache) | les types du centre, de la demande, du contenu |
| `windows-registry` | 0.100.0, crates.io | MIT OR Apache-2.0 | 13 829 octets | **non** | défaut ; Windows seulement |
| `windows` (options de plus) | 0.62.2, déjà dans `Cargo.lock` | MIT OR Apache-2.0 | — | oui | `UI_Notifications`, `Data_Xml_Dom` (projections WinRT), `Win32_UI_Shell` (sous-classe), `Win32_UI_Controls` (bulles, si retenues), `Win32_Graphics_Dwm` ; `[à vérifier]` : aucune ne tire une crate absente de `Cargo.lock` |
| `x11rb` | 0.13.2 (la version que winit tire), crates.io | MIT OR Apache-2.0 | ≈ 220 000 octets (0.14.0 : 219 227 ; 0.13.2 non relue) | **dans le cache** ; tirée par winit sous Linux | `randr` (identité des écrans) ; aucune liaison C |
| `zbus` | 6.5.0, crates.io | MIT | 549 898 octets, plus sa chaîne asynchrone `[à vérifier]` | **non** ; aussi demandée par `interface-de-jeu.md` (`accesskit_unix`) | Linux seulement ; une seule version pour tout le dépôt |
| `ashpd` | 0.14.3, crates.io | MIT | 135 586 octets | **non** | Linux seulement ; portails « choix de fichiers », « réglages », « notification » ; sans GTK |
| `drag` | 2.1.1, crates.io | Apache-2.0 OR MIT | 49 809 octets | **non** | Windows et macOS seulement |
| `arboard` | 3.7.0 (déjà demandée par `interface-de-jeu.md`) | MIT OR Apache-2.0 | 54 873 octets | non | celles de `interface-de-jeu.md` |

Bibliothèques du système, hors de `deny.toml` : aucune neuve sous Windows et macOS ; sous Linux, aucune liée (le serveur D-Bus et le portail sont des services du bureau, pas des bibliothèques) ; `zenity` est un programme lancé, jamais lié. **Chaque téléchargement est une question au mainteneur : question 17 du §13.4.**

**14.12 Les lots (point 11 de la demande).** **Aucun n'est sur le chemin de la première fenêtre** (`P2-lots.md` : `exemple-L1` montre la mire dans une fenêtre au cadre du système, de rôle `Main`, `header = system`). Ils partent après la porte de P1 et après `fenetre-L1`, comme les autres lots de ce design (question 7 (a), DEC-251), sauf réponse autre du mainteneur à la question 18 ; chacun suit la procédure entière. Fichiers : aucun partagé, sauf les lignes d'enregistrement de `src/module.rs` et de `Cargo.toml` de `t3dd_system_ui`, que possède `systeme-L1`, et la ligne de chaque lot de frontière dans le `src/lib.rs` de sa crate (l'exception de partage du §14).

| Lot | Contenu | Fichiers possédés | Attend | Critère de fin | Essais nommés |
|-----|---------|-------------------|--------|----------------|---------------|
| `systeme-L1` | la crate `t3dd_system_ui` et son module (déclaration, offre et prise du service du fil principal, crochet de création), `WindowRole` et `window.create` complété, le lien des fenêtres par plateforme (14.2, sauf la feuille de macOS et la désactivation de Windows), x11rb, la place gardée et les commandes `window.placement.*` | `crates/t3dd_system_ui/**` sauf `src/shell/{header,popup,menu,dialog,notify,drag,tips}/**` ; dans `t3dd_platform`, un fichier neuf du module `window` pour le rôle et l'offre `main_thread_hooks`, nommé au départ du lot contre `develop`, et une ligne du traitement des demandes de `fenetre-L1` (l'exception de partage du §14) | `fenetre-L1`, `core-L6` | les essais passent sur macOS ; compilés et essayés par la CI de Windows et de Linux | `system_ui_off_costs_nothing`, `every_window_shares_one_device`, `placement_saved_after_a_plain_move`, `placement_returns_to_the_named_display`, `placement_unplugged_display_falls_back`, `placement_survives_a_kill` |
| `win32-pont-L2` | FW10, FW13, FW14, FW15 ; leurs marques PW dans l'annexe | `crates/t3dd_win32_bridge/src/shell/{header,owner,metrics}.rs` | `win32-pont-L1` | audit de chaque appel fait ; CI de Windows | `header_hook_released_before_the_window`, `owner_lock_reenables_on_error` |
| `apple-pont-L2` | FA5, FA6, FA8 ; leurs marques PA | `crates/t3dd_apple_bridge/src/shell/{header,sheet,notify}.rs` | `apple-pont-L1` | audit fait ; essais sur la machine de mesure | `system_buttons_follow_the_header_height`, `sheet_ends_before_its_windows` |
| `systeme-entete` | 14.3 : la carte d'en-tête et sa case double, son service par plateforme, double clic, clic droit, bords | `crates/t3dd_system_ui/src/shell/header/**` | `systeme-L1`, `win32-pont-L2`, `apple-pont-L2` | les quatre essais du point 14.3 | `header_map_read_never_waits`, `window_header_drags_and_keeps_system_buttons`, `snap_menu_hit_is_the_maximize_button`, `double_click_follows_the_system_preference` |
| `systeme-surgissantes` | 14.5 : la réserve, le placement, la fermeture, la bulle à nous ; B11 | `crates/t3dd_system_ui/src/shell/popup/**`, `bench/surgissantes/**` | `systeme-entete` | B11 lancé sur la machine de mesure, résultat versé | `popup_flips_at_the_work_area_edge`, `popup_takes_the_scale_of_its_display`, `popup_from_pool_allocates_nothing`, `hidden_pool_costs_no_wake` |
| `systeme-menus` | 14.4 et 14.6 (menus) : la barre de menus (macOS ; Windows et Linux selon la question 13), le menu ouvert en un point (FW11, FA7, et notre menu sous Linux), la demande 23 | `crates/t3dd_system_ui/src/shell/menu/**` ; `crates/t3dd_win32_bridge/src/shell/menu.rs` ; `crates/t3dd_apple_bridge/src/shell/menu.rs` | `systeme-surgissantes` (le repli de Linux) | un menu du clic droit du système sous macOS ; CI de Windows et de Linux | `context_menu_keeps_presenting`, `menu_choice_arrives_as_a_record` |
| `systeme-dialogues` | 14.6 et 14.7 : alertes et boîtes de fichiers, `t3dd-os-dialog`, la demande 24 | `crates/t3dd_system_ui/src/shell/dialog/**` | `systeme-L1` ; la feuille de FA6 | une alerte et une boîte de fichiers en feuille sous macOS ; CI | `modal_alert_keeps_the_simulation_running`, `file_dialog_never_blocks_the_main_loop`, `person_only_alert_refuses_a_command_answer` |
| `systeme-notifications` | 14.6 : les trois chemins et le refus dit | `crates/t3dd_system_ui/src/shell/notify/**` | `systeme-L1`, FA8 | une notification du système sous macOS depuis un paquet (question 15) ; CI | `notification_refusal_is_said_never_drawn`, `notification_without_bundle_never_calls_the_center` |
| `systeme-glisser` | 14.6 : glisser vers le bureau (Windows, macOS ; XDND sous X11), entre nos fenêtres | `crates/t3dd_system_ui/src/shell/drag/**` | `systeme-L1` | un fichier glissé de l'éditeur au Finder ; CI | `os_drag_ends_with_its_effect` |
| `systeme-bulles-systeme` | FW12, FA9, seulement si la question 14 retient les bulles du système | `crates/t3dd_win32_bridge/src/shell/tips.rs`, `crates/t3dd_apple_bridge/src/shell/tips.rs`, `crates/t3dd_system_ui/src/shell/tips/**` | `systeme-surgissantes` | — | `system_tip_follows_its_rect` |

**Ce que l'aperçu (`examples/p2-apercu`, provisoire) peut employer, et quand** : il n'a pas le droit d'`unsafe` (aucune frontière hors de `crates/`) ; **dès maintenant**, ce qui est sûr et déjà dans le cache, si le mainteneur accorde les dépendances : l'en-tête de macOS par winit (DS3) et `drag_window`, `rfd` pour l'alerte en feuille et les boîtes de fichiers sous macOS (ce que l'inventaire, H2 et H8, attendait) ; **après `systeme-L1`** : les rôles, la place gardée, une seule carte graphique pour toutes ses fenêtres (H6) ; **après `systeme-surgissantes`** : les listes, le sélecteur de couleur et les bulles dans des surgissantes (H4, H5, H6) ; **après `systeme-menus`** : le menu du clic droit du système (H3) ; **après `systeme-notifications`** : les notifications, si l'aperçu est lancé depuis un paquet (H7).

**14.13 Ce que cet amendement demande aux autres designs** (texte à reprendre tel quel) :

- **`interface-de-jeu.md`** : « (demande 26, réponse de `presentation.md` amendement 14) L'interface publie, pour chaque fenêtre à en-tête à nous, la carte de ses zones (`HeaderMapWriter::publish` : `Drag`, `Minimize`, `Maximize`, `Close`, `Client`) à chaque mise en page qui la change ; `Interaction` gagne le drapeau « zone qui déplace la fenêtre » et le rôle « bouton de fenêtre », dessiné sous Windows et Linux, absent sous macOS où le rectangle des boutons du système est lu par `window.get` (`system_buttons_px`). Une surface qui s'ouvre par-dessus le contenu d'une racine d'éditeur se demande par `window.popup.create` (ou `PopupRequest`) et se dessine dans la fenêtre rendue ; la pile des surgissantes reste à l'interface, qui route les touches de l'ouvreuse à la surgissante du haut et ferme la pile sur les causes de `window.popup.closed`. Le menu du clic droit et le menu sous un bouton se donnent par `window.context_menu.create` avec les rangées résolues de la demande 23 ; leur choix revient comme `MenuRowChosen`. Une confirmation qui fait perdre le travail passe par `window.alert.create { person_only: true }`. Les notifications passent par `window.notification.create` ; un refus se range dans la ligne d'état et le journal, jamais dans une surface flottante. Une racine de jeu garde ses surcouches dessinées. »
- **`gpu.md`** : « (amendement 14 de `presentation.md`) Une surface peut être demandée **avec un fond transparent** (alpha prémultiplié : la couche non opaque sous Metal, le mode de composition prémultiplié sous Vulkan, une chaîne de composition sous Direct3D 12) pour une surgissante dont les coins ou l'ombre ne viennent pas du système ; sans cette capacité, la surface est opaque et c'est dit. Une surface de petite taille (une bulle) et une surface cachée en réserve ne prennent rien de plus que leurs images. Une seule carte graphique ouverte sert toutes les fenêtres (déjà la règle) ; `create_surface` sur une fenêtre de rôle `Popup` ne demande aucun objet de plus que sur une autre. »
- **`core.md`** : « (amendement 14 de `presentation.md`) Une ligne de la table des modules (§3.2) : `system_ui`, crate `t3dd_system_ui`, couche 2, requiert `window`, actif par défaut pour l'hôte « éditeur », non pris par défaut pour l'hôte « jeu » ; `window` offre `main_thread_hooks`, que `system_ui` prend. »
- **`commandes.md`** : « (amendement 14 de `presentation.md`) La confirmation par une personne (§3.9.2, DEC-274) peut s'afficher par `window.alert.create { person_only: true }` ; sa réponse ne s'écrit que par l'entrée réelle d'une personne : `window.alert.set` la refuse (`window.alert_person_only`). »
- **`docs/architecture/crates.md`** (par l'agent qui conduit, à la validation) : la crate `t3dd_system_ui` en couche 2 ; le périmètre élargi de `t3dd_win32_bridge` et `t3dd_apple_bridge`.
- **l'export de P8** : « l'exécutable de l'éditeur et d'un jeu Windows porte un manifeste qui active les contrôles communs version 6 (la boîte de tâche, pour des boutons d'alerte à nos libellés) ; sous macOS, l'éditeur se livre en paquet d'application signé, avec un identifiant (les notifications l'exigent, DS10). »
- **`editeur.md`** (à écrire) : la `key` de chaque fenêtre de l'éditeur et son rôle (réglages : `Editor` ; confirmations : `Dialog` ; listes, sélecteurs, palette, choix d'un asset : `Popup`).

**14.14 Ce qui n'a pas pu être établi** (chacun levé par le lot nommé) : que la boucle de suivi d'un menu de Windows distribue les messages de winit et le réveil de la file des demandes (`win32-pont-L2`) ; qu'une fenêtre sans bordure de winit puisse refuser de devenir fenêtre clé sous macOS (`apple-pont-L2`) ; la clé exacte du registre pour l'identifiant d'une application non empaquetée, utilisateur ou machine (DS9, `systeme-notifications`) ; qu'une signature locale suffise au centre de notifications de macOS (`systeme-notifications`, question 15) ; le menu global de Linux hors de KDE, la clé de disposition des boutons hors de GNOME, `_GTK_SHOW_WINDOW_MENU` hors de GNOME, le dépôt de fichiers de winit 0.30 sous Wayland (`systeme-L1`, `systeme-glisser`) ; qu'`arboard` inscrive un format à nous (`interface-de-jeu.md`) ; la taille de la chaîne asynchrone de `zbus` ; ce que coûte en mémoire une surgissante en réserve (B11) ; ce que la version 0.31 de winit, encore en préversion, ajoutera (surgissantes, menu de fenêtre sous Wayland). Rien de ce point n'a été essayé sur une machine Windows ou Linux : tout y est conçu sans être mesuré.

**14.15 Les questions pour le mainteneur** : questions 12 à 18 du §13.4, ci-dessus. Ce que chacune bloque : 12 (les boutons sous Linux) le lot `systeme-entete` sous Linux ; 13 le lot `systeme-menus` hors de macOS ; 14 le lot `systeme-bulles-systeme` ; 15 le critère de fin de `systeme-notifications` ; 16 le réglage `window.linux_backend` et peut-être une crate-frontière ; 17 tout lot qui tire une dépendance absente de la machine ; 18 l'ordre des lots.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-29
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-29 (DEC-251) ; lignes écrites à sa demande par l'agent qui conduit (DEC-225). Ses réponses aux huit questions du §13.4, toutes par questionnaire le même jour, toutes l'option recommandée : 1 (a) dater une touche à sa réception, l'heure du système là où un chemin natif la donne (à sa question « winit, c'est quoi, et il n'y a pas mieux ? », la comparaison du §10 lui a été dite : il garde winit) ; 2 (a) le module des outils de faible latence des fabricants pris par défaut pour un jeu, l'outil du fabricant quand le pilote l'offre, notre pilote de rythme sinon ; 3 (a) le seuil de C-7 : médiane au plus 1,5 période d'écran et p99 au plus 2,5 périodes ; 4 (a) les bibliothèques livrées avec le jeu (XeLL, GameInput) : pas en P2 ; 5 (a) `libudev` admise comme une bibliothèque du système, dite au rapport ; 6 (a) l'écart sur la caméra relue par la carte accepté pour la porte de P2 ; 7 (a) les quatre crates-frontière de ce design attendent la porte de P1 (DEC-242 n'est pas étendue) ; 8 (a) la liaison d'OpenXR se fait dans les crates-frontière de `gpu.md`. Un amendement porte ces réponses au corps du design. Aucun code de ses crates avant la porte de P1.
