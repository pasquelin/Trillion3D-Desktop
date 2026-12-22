# 380 — `frame-attente-mesure`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : Boucle d'image : mesure du retard du réveil

## Contenu

[`frame-attente-mesure`](../../P1-coeur-du-moteur/002-boucle-d-image) (inscrit le 2026-12-19, choix du mainteneur) — mesurer le retard du réveil du conducteur (`002-boucle-d-image/002-architecture-conducteur-et-lots.md` A22.6, `014-decoupage-en-lots.md`) ; vu par `frame-echeance-au-repos-sure` : jusqu'à 100 ms de retard sous la charge de fils de même classe

**À mesurer aussi (#143, 2026-12-22).** Les essais ne bornent plus le retard d'une échéance servie au
repos : cette mesure revient au banc `bench/prep-frame-attente`, partie A, avec la classe du
conducteur posée. Rejoue-la aussi sur une machine macOS virtuelle. Une trace, qui n'est pas un chiffre
de banc, y a montré des attentes de 20 ms en retard de 30 à 37 ms en moyenne, sans le moteur et sans
classe posée (`park_timeout`, `sleep` et attente d'une condition de la bibliothèque standard ;
passage 50999768218). Au même passage, les services au repos du moteur avaient de 36 à 46 ms de retard
moyen dans les deux premiers repos.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
