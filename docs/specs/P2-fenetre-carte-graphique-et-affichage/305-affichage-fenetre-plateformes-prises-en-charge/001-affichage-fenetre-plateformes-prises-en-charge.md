# 305 — `fenetre-L2`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : remis par fenetre-L1 (presentation.md amendement [`022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design`](../011-affichage-a-l-ecran-et-latence/amendements/022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design.md) points 3, 4, 8, 16 et 21 (i)) : window

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `fenetre-L2`
- **Design** : `presentation.md` §14 (plateformes)
- **Fichiers accordés en plus de la ligne du design** : **remis par `fenetre-L1`** (`presentation.md` amendement [`022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design`](../011-affichage-a-l-ecran-et-latence/amendements/022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design.md) points 3, 4, 8, 16 et 21 (i)) : `window.display.config_retries` (FW5, la frontière de Windows) ; le choix d'un mode vidéo par `window.display.get` (point 3) ; **plage de cadence variable et capacités HDR, sa part (point 21 (i))** : sous macOS, les intervalles minimal et maximal de l'écran et les trois marges EDR, par la frontière d'Apple, dans `DisplayInfo` ; la zone sûre de `[safe_area]` (`safe_area_px`, absente tant que ce chemin natif manque) ; la ligne `platform.a11y.screen_reader` de `KNOWN_FACTS` avec les faits `platform.a11y.*` (point 16) ; fichiers en plus : `crates/t3dd_platform/src/display.rs`, `src/settings/base.rs`, `src/commands/display.rs`, `src/facts.rs`, et `crates/t3dd_settings/src/fact.rs` (la ligne de `KNOWN_FACTS`)
- **État** : **pas lancé** : attend `fenetre-L1`, `presentation-L1`, `win32-pont-L1`, `apple-pont-L1` ; **reçoit de `presentation-L1`** (`presentation.md` amendement [`024-ce-que-le-premier-temps-de-presentation-l1-a-code-autrement`](../011-affichage-a-l-ecran-et-latence/amendements/024-ce-que-le-premier-temps-de-presentation-l1-a-code-autrement.md) ligne 3, inscrit par le conducteur le 2026-12-10) : la fin d'une vie de la boucle (arrêt ou rechargement du module `window`, arrêt du moteur) passe elle aussi par l'état « en fermeture » sans attendre le départ des surfaces, la boucle différant la fin de sa vie

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
