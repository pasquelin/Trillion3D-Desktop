# 172 — `demarrage-etalonnage`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : l'étalonnage du chronomètre sort du chemin de démarrage : environ 210 ms observés sur 450 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `demarrage-etalonnage` (`core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 16 (j), 2026-11-27 ; **à ouvrir**)
- **Contenu** : **l'étalonnage du chronomètre sort du chemin de démarrage** : environ 210 ms observés sur 450 ms de démarrage, pour un budget de 20 ms (Q-7) ; une tâche de service, le chronomètre lit l'horloge du système jusqu'à sa fin ; **`002-boucle-d-image/004-point-de-service-et-publication.md` A13.95 (e)** (2026-11-28) : ce lot regroupe les mesures de la machine faites au démarrage : il lance aussi la mesure de saturation des copies (`memory.copy_saturation_threads` : quand, sur quels fils, jamais dans une frame), la range par machine dans `os.user_cache_dir` et publie le fait ; la règle et ses trois réglages viennent de `frame-L4`
- **Fichiers possédés** : à fixer à son départ (le chronomètre du socle, la façade)
- **Dépend de** : `core-L7a`
- **Critère de fin** : `bench/demarrage` confirme
- **Tests et bancs portés** : à fixer à son départ

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
