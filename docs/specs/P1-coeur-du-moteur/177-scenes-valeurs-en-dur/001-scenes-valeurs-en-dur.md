# 177 — `levee-scene`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_scene : la déclaration SceneDocumentSettings (9 réglages lus) ; les bornes du format 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `levee-scene`
- **Contenu** : `t3dd_scene` : la déclaration `SceneDocumentSettings` (9 réglages lus) ; les bornes du format nommées ; `compact_dead_factor` ; la fenêtre d'ancêtres en réglage de build ; la documentation de `DiffWindow` ; 51 constantes (`006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` A19). Il crée le module `src/settings/` et y crée vide le fichier de `scene-L7`. Taille estimée : 450 lignes. Aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main
- **Fichiers possédés** : `crates/t3dd_scene/src/**` des lots fusionnés, `src/settings/**` (repris de `scene-L7`)
- **Dépend de** : reprise de `core-LT5` ; fini avant `scene-L4`
- **Critère de fin** : idem
- **Tests et bancs portés** : tests de la crate, avec et sans l'option `engine`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
