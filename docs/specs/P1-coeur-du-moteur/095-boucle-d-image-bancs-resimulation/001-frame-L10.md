# 095 — `frame-L10`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : DEC-136 : bancs bench/resimulation, bench/session-solo (« accord » entre le build solo et 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/040-lots-lignes-de-tableau-frame-l6b-frame-md.md`

- **Id** : `frame-L10`
- **Contenu** : **DEC-136** : bancs `bench/resimulation`, `bench/session-solo` (« accord » entre le build solo et le build multijoueur, « porte », « pas », « binaire ») ; **2026-11-29** : la règle des modules hors de la piste principale est `frame.md` amendement 20 point 185 et `core.md` amendement 25 point 74 (et non plus `frame.md` point 144)
- **Fichiers possédés** : `bench/resimulation/**`, `bench/session-solo/**`
- **Dépend de** : `frame-L9` ; `frame-L7` ; `core-L7b` ; `ecs-L8` ; `scene-L7`
- **Critère de fin** : cibles de `frame.md` §3.15 publiées ; accord tenu ; coût du solo dans le bruit ; aucun symbole témoin des options dans le build solo
- **Tests et bancs portés** : bancs, agent de mesures ; **question ouverte, à faire trancher par un architecte avant ce lot** (`frame.md` amendement 16 point 144) : un module n'est installé que dans le monde de la piste principale ; dire comment une piste appariée reçoit ses ressources

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
