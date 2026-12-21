# Machine de mesure

> Résout `<MACHINE_REF>` du brief. Décision du mainteneur du 2026-11-16 (DEC-001).
>
> **Règle d'or (DEC-148, 2026-11-18) : cette machine n'est pas une référence.** Elle est la
> machine de mesure du moment : les bancs y tournent, rien d'autre. Le moteur vise toutes
> les plateformes et tous les matériels à égalité ; aucun design ne prend ses traits
> (Apple, Metal, mémoire unifiée, pages de 16 Kio, 8 + 4 cœurs, un seul GPU) pour cas
> général. Les tables ci-dessous disent ce qui se **mesure** ici, pas ce que le moteur
> **vise**. Chaque nouvelle machine du mainteneur devient une machine de mesure de plus.

## Fiche

| | |
|---|---|
| **Modèle** | MacBook Pro 16 pouces, identifiant `Mac14,6` |
| **Puce** | Apple M2 Max |
| **CPU** | 12 cœurs : 8 performance + 4 efficacité |
| **GPU** | intégré, 38 cœurs, mémoire unifiée |
| **Mémoire** | 96 Go |
| **Stockage** | SSD NVMe interne, 1 To |
| **Écran** | intégré Liquid Retina XDR, 3456 × 2234, fréquence variable `[fréquence maximale à relever en P2]` |
| **OS** | macOS 27.0 (build 26A428) |
| **API graphique** | Metal ; le système annonce Metal 4 |
| **Ligne de cache** | 128 octets |
| **Page mémoire** | 16 Kio |
| **Outils** | Xcode 27.2 ; Rust stable 1.100.0 (`aarch64-apple-darwin`, DEC-118 ; 1.99.1 en P0) ; Tracy 0.14.1, protocole 82 : interface (`tracy-profiler`), capture sans fenêtre (`tracy-capture`), export CSV (`tracy-csvexport`) |

Tracy est compilé depuis sa source, à la version que `tracy-client` embarque : l'interface
et le programme instrumenté ne se connectent que s'ils parlent le même protocole. Quand
la version de `tracy-client` change, Tracy se recompile à la version correspondante ;
celle d'un gestionnaire de paquets, toujours la dernière, ne convient pas forcément.

Valeurs relevées sur la machine le 2026-11-16. Un rapport qui mesure sur une autre
configuration (autre OS, autre écran, batterie) le dit explicitement.

## Ce que ce choix change

Le brief cite des technologies de trois plateformes. Sur cette machine, seule la famille
Apple est exécutable. Conséquences, à connaître avant tout design :

### Chemin prioritaire

| Domaine | Chemin mesuré ici |
|---------|-------------------|
| Backend graphique | Metal, via `objc2-metal` |
| Bindless | argument buffers niveau 2 |
| Upscaling | upscaler maison + MetalFX |
| I/O | Metal IO |
| Présentation | CAMetalLayer configuré pour faible latence |
| SIMD | NEON |
| Niveau de CPU du build | `apple-m1` au minimum, `apple-m2` pour les bancs |

### Non mesurable ici

Ces éléments restent dus par le brief pour leur plateforme. Ils sont **écrits** et compilés,
validés en CI (par des pilotes logiciels quand ils existent), **bloqués et visibles** sans
le matériel, et mesurés dès qu'une machine qui les porte existe (DEC-142, DEC-148 (5), qui
remplace DEC-047) ; les rapports les écrivent « conçu sans être mesuré » d'ici là (DEC-048).

| Élément du brief | Raison |
|------------------|--------|
| Backend Vulkan natif | pas de pilote Vulkan natif sous macOS ; une couche de traduction existe mais ne vaut pas mesure |
| Backend D3D12, flip model DXGI, PIX | Windows uniquement |
| DLSS, DLSS FG, NVIDIA Reflex, Aftermath | matériel NVIDIA |
| XeSS | non disponible sous macOS |
| AMD Anti-Lag 2, FSR FG | hors macOS |
| DirectStorage, décompression GPU GDeflate | Windows |
| io_uring, BOLT, mold | Linux |
| Niveau x86-64-v3, AVX2 | puce ARM |
| Work graphs | D3D12 |

### À adapter

L'intention du brief s'applique, le mécanisme diffère. Chaque point est à confirmer dans
le design du chantier indiqué, documentation Apple à jour à l'appui.

| Intention du brief | Sur cette machine | À confirmer en |
|--------------------|-------------------|:---:|
| Affinité des threads critiques | pas d'épinglage strict sur Apple Silicon ; classes de qualité de service, groupes de travail temps réel pour l'audio | P1 |
| Un worker par cœur physique | le nombre de workers se lit sur la machine et suit ses changements (DEC-105) ; ici, les 8 cœurs performance servent l'image, les 4 cœurs efficacité le travail de fond (DEC-108) | P1 |
| Grandes pages | pages de 16 Kio, pas de grandes pages exposées | P1 |
| Plusieurs files GPU avec timelines | plusieurs files de commandes sur un device, événements partagés | P2 |
| Mode Mailbox | pas de mode nommé ainsi ; synchronisation d'affichage désactivable, lien d'affichage Metal | P2 |
| Marqueurs Reflex | marqueurs du moteur seuls + horodatage de présentation ; pas de capteur sur l'écran, la latence se publie comme latence mesurée par le moteur (DEC-157) | P2 |
| Cache de pipelines sur disque | archives binaires de pipelines Metal | P2 |
| RenderDoc | débogueur Metal de Xcode, Instruments | P2 |
| Liaison rapide en dev (mold) | éditeur de liens Apple récent ou lld ; à mesurer | P0 |
| Cranelift en dev | disponibilité sur `aarch64-apple-darwin` et canal requis | P0 |
| Ray queries matérielles | API présente, pas d'accélération dédiée sur M2 ; le repli logiciel est le chemin réaliste | P10 |
| GPU à tuiles | cibles sans mémoire, shaders de tuile, passes fusionnées : à exploiter (T-GPU-8) | P2 |
| Variable rate shading | mécanisme Metal différent | P3 |
| Atomics 64 bits en compute | présents à partir de la génération de GPU du M2 d'après la lecture de l'app de référence, absents du M1 : le plancher « apple-m1+ » du brief et la géométrie virtualisée sont en tension. Dans l'app de référence la condition porte aussi sur le système : macOS 15 au minimum | P10 |

## Ce que la lecture de l'app de référence dit de cette plateforme

Constats issus des specs (détails dans `docs/specs/`). Ils fixent le point de
comparaison : sur Mac, l'app de référence n'utilise pas tout ce que le brief vise.

- Dans le backend Metal de l'app de référence, une seule file GPU : pas de calcul asynchrone
  (la spec `P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/`).
- Aucun allocateur de ressources transitoires avec recouvrement mémoire sur Metal
  (la spec `P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/`).
- L'itération à chaud la plus aboutie de l'app de référence n'existe pas sous macOS
  (la spec `P1-coeur-du-moteur/008-modules-et-compilation/`).
- La mesure de latence de l'app de référence repose sur une technologie absente du Mac
  (la spec `P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/`).
- Sur macOS, un jeu est plafonné à quatre workers par défaut, sans distinction entre
  cœurs performance et efficacité (la spec `P1-coeur-du-moteur/005-ordonnanceur-de-taches/`).
- La géométrie virtualisée de l'app de référence, et avec elle ses ombres virtuelles, exigent sur Mac
  la génération de GPU du M2 et macOS 15 au minimum (la spec `P10-rendu-avance/021-geometrie-a-detail-infini/`,
  la spec `P10-rendu-avance/025-ombres-detaillees/`).
- Sur Mac, l'app de référence n'active le ray tracing qu'au niveau de shader le plus récent de
  Metal, donc avec la génération de GPU du M2 et macOS 15 au minimum, comme pour la
  géométrie virtualisée et les ombres virtuelles ; un M1 n'en a pas. Le source ne dit
  rien d'une accélération matérielle dédiée (la spec `P10-rendu-avance/022-eclairage-global/`).
- Le backend Mac de l'app de référence ne se déclare pas « GPU à tuiles » et ne tire pas parti de
  cette architecture des GPU Apple (la spec `P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/`, la spec `P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/`) : c'est un
  terrain où le moteur peut faire nettement mieux (T-GPU-8).
- D'après la lecture, sans essai `[à vérifier]`, le backend Metal de l'app de référence ne prend pas
  en charge les ressources réservées : ses tampons de pages y sont des allocations
  ordinaires (la spec `P10-rendu-avance/021-geometrie-a-detail-infini/`). Ce que Metal offre se vérifie dans la
  documentation Apple.

Conséquence pour la comparaison : un écart mesuré ici entre le moteur et l'app de référence ne se
transpose pas à une plateforme où le backend de l'app de référence est complet.

## Protocole de mesure sur un portable

- Secteur branché, batterie chargée, mode d'énergie « haute performance ».
- Écran intégré, luminosité fixe, aucune application au premier plan autre que le banc.
- État thermique relevé au début et à la fin ; un banc de plus de quelques minutes note
  la dérive du temps de frame.
- Résolution et fréquence de rendu écrites dans la fiche du banc : l'écran est à fréquence
  variable, et la résolution native est élevée.
- Les mesures de CI hébergée ne valent pas mesure de performance : les bancs se lancent
  sur cette machine.

## Si une seconde machine arrive

Ajouter sa fiche ici, basculer les lignes concernées de « non mesurable » vers
« mesurable » (DEC-148 (5), qui remplace DEC-047 ; DEC-048). Les rapports publient alors une colonne par machine.
