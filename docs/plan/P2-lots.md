# P2 — Lots de code : conduite

> Pour l'agent qui conduit le chantier. Les lots de P2 sont ceux du §14 de chaque design
> validé de P2 : **la table du design fait foi** pour le contenu, les fichiers, les
> dépendances et le critère de fin d'un lot. Ce document ne recopie pas ces tables : il
> tient la conduite (ce qui peut partir, et quand), l'état de chaque lot lancé, et les
> fichiers accordés en plus pendant un lot.

## Ce qui peut partir, et quand

- **Avant la porte de P1 (DEC-242)** : le code des seules crates-frontière de `gpu.md`,
  sur deux places de plus (un auteur, ou une relecture, qui compte pour deux) :
  `metal-pont-L1` d'abord (la seule que la machine de mesure exécute), puis
  `metal-pont-L2`, `vulkan-pont-L1`, `vulkan-pont-L2`, `d3d12-pont-L1`, `d3d12-pont-L2`.
  Ces crates n'emploient rien du moteur.
- **Tout le reste du code de P2** (`gpu-L1` et la suite, les réalisations, les modules)
  attend la porte de P1, et la fusion dans `develop` de ce que chaque lot emploie de P1
  (table du §14 de `gpu.md`).
- Une crate-frontière est inscrite dans `tools/frontieres-autorisees.txt` par l'agent qui
  conduit, le dossier fait (DEC-086) ; le rapport de chantier le dit. Le contrôle refuse une
  frontière dont le dossier n'existe pas : l'inscription se fait donc **sur la branche du
  lot**, par l'agent qui conduit, juste après le commit de l'auteur qui crée la crate (son
  squelette, sans aucun `unsafe`) ; l'auteur ne code qu'ensuite.
- Chaque lot suit la procédure entière : auteur, conformité courte, relecture complète
  jusqu'à un tour propre, conformité finale, contrôles, fusion dans `develop`.
- Une dépendance externe qui n'est pas déjà sur la machine ne se télécharge qu'avec l'accord
  du mainteneur : l'auteur travaille hors ligne et s'arrête s'il en manque une.
- **À écrire par l'agent qui conduit, avant le premier lot de `t3dd_gpu` qui encode** (`gpu.md` §13.6, amendement 1 ligne 28) : l'amendement d'`ordonnanceur.md` « une tâche d'amorçage par worker » (lancer une fois, hors image, une tâche donnée sur chaque worker de frame et de service, et sur tout worker ajouté en marche avant qu'il reçoive du travail). La crate-frontière Metal n'en dépend pas : elle offre la fonction d'amorçage, que son appelant lance.
- **Reste à écrire par l'agent qui conduit** (`gpu.md` §13.6), chacun avant le lot qui en dépend : l'amendement « réouverture en cascade » de `core.md` (avant `gpu-L8`) ; l'amendement « choix de la version d'un nœud » d'`ordonnanceur.md` (avant `offload-L1`) ; l'entrée de `deny.toml` qui refuse `ash` tant que `tracel-ash` sert (au premier lot de `t3dd_vulkan_bridge`). Fait le 2026-11-27 : la ligne `offload` de la table des modules (`core.md` amendement 26).

## Lots lancés

| Lot | Design | Fichiers accordés en plus de la ligne du design | État |
|-----|--------|--------------------------------------------------|------|
| `metal-pont-L1` | `gpu.md` §14 | sa ligne de `tools/crates.tsv` et la carte régénérée, dans le commit qui crée la crate (DEC-226) ; dans le `Cargo.toml` racine, les seules clés `objc2-metal` (ses options), `objc2-quartz-core`, `block2`, `raw-window-handle` (`gpu.md` amendement 1 point 20) et `arc-swap` (point 25 ; déjà dans le cache de cargo de la machine) ; `Cargo.lock` ; **`gpu.md` amendement 2** (ligne 23, DEC-246) : dans `tools/check.sh`, la seule étape `bridge-alloc`, et dans le `Cargo.toml` racine son seul profil ; **pas** `.github/workflows/ci.yml` (demandé à `workspace.md`) ; `tools/check.sh` est tenu par `core-LT5` jusqu'à sa fusion : le lot écrit son étape en dernier, dans un commit à part, et reprend `develop` après cette fusion ; **précisé le 2026-11-28** (à écrire à `gpu.md` par son prochain amendement) : `crates/t3dd_metal_bridge/tests/surface.rs`, un binaire d'essai **sans harnais** (`harness = false` dans le `Cargo.toml` de la crate), parce que les appels de la couche de présentation exigent le fil principal et que le harnais d'essai lance chaque essai sur un autre fil ; il dit le nom et le résultat de chaque essai, sort en échec au premier échec, et accepte les arguments que les étapes de `tools/check.sh` lui passent ; l'étape `bridge-alloc` nomme les crates-frontière qui existent, chaque lot qui en crée une l'y ajoute | lancé le 2026-11-27, en deux temps : le squelette de la crate (fait, `1387d537`) ; la crate inscrite au fichier des frontières par l'agent qui conduit (fait, sur la branche du lot) ; le code : d'abord ce qui n'a aucun `unsafe` de structure, puis, l'amendement 1 de `gpu.md` relu en quatre passes et committé le 2026-11-27, la table des objets en cases `arc-swap` et les marques des lignes P171 à P177 et P179 ; **première partie rendue le 2026-11-27** (`67a3db39` sur la branche du lot, environ 7 100 lignes : l'appareil et ses files, les ressources, l'ensemble de résidence, la passe d'effacement, les copies, la lecture retour, la soumission, la table des objets en cases `arc-swap` ; 46 essais sur la vraie carte, sanitiseurs de fils et de mémoire propres) ; conformité courte lancée ; **reste `surface.rs`** (la couche de présentation), à écrire après la lecture des pages d'Apple que l'auteur n'a pas pu faire (P169, P170, P171, P172, P174, P177, P179 ; trois constantes imposées) et l'amendement 2 de `gpu.md` (les attentes d'un lot données à son ouverture, le refus `gpu.not_resident_yet`, les codes de refus, les objets à libérer plus tard, ce qui est public), par l'architecte dès que la place du papier est libre ; **premier jeu de corrections rendu le 2026-11-27** (`6710c896` : dix points de la conformité courte, 55 essais, sanitiseurs propres, un essai compte zéro allocation sur le chemin d'une image) ; **`gpu.md` amendement 2 committé le 2026-11-28** après trois contrôles (DEC-246) ; **seconde partie lancée le 2026-11-28** d'après la liste finale de l'architecte (la couche de présentation dans une vue fille, les attentes d'un lot à la soumission, les coupures, les réserves, la résidence par un bit du mot d'état, `discard`, P182 et P183, l'étape `bridge-alloc`) ; puis conformité courte et relecture complète sur les deux places de DEC-242 ; **première moitié de la seconde partie rendue le 2026-11-28** (`25d638c6`, 11 commits : les codes de refus du §9, tvOS et visionOS refusés par leur nom, l'ouverture et la destruction avec sa seule attente bornée, le bit « prête », les attentes à la soumission et plusieurs lots par envoi, l'étape `bridge-alloc` et son profil : zéro allocation sur la machine de mesure ; 63 essais, sanitiseurs propres, 25 `unsafe` inchangés) ; **reste, chez l'auteur** : la surface (la fenêtre), les réserves, les coupures, l'anneau d'envoi, la case d'une vue en attente, la chaîne des cases de lecture, les objets à libérer plus tard, P182 et P183 ; puis conformité courte et relecture complète |
