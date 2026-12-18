# 320 — `vulkan-pont-xr`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : openxr 0.22.0 au Cargo.toml racine, sans option par défaut (téléchargement à demander au m

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `vulkan-pont-xr`
- **Design** : `gpu.md` amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](../010-carte-graphique/amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md) (la liaison d'OpenXR dans la crate-frontière Vulkan : F33 `create_xr_session`, P196 à P200, sous l'option Cargo `xr`)
- **Fichiers accordés en plus de la ligne du design** : `openxr` 0.22.0 au `Cargo.toml` racine, sans option par défaut (téléchargement à demander au mainteneur) ; les pages des extensions de liaison à lire et à dater, la fonction reste bloquée (`gpu.path_blocked`) tant qu'elles ne le sont pas
- **État** : **pas lancé** : attend la porte de P1 (DEC-251, réponse 7 : DEC-242 n'est pas étendue) et `vulkan-pont-L1` ; avant `xr-L1`

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
