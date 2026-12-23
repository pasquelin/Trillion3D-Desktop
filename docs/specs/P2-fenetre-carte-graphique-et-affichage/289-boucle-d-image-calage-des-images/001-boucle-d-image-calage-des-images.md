# 289 — `frame-calage-images`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : pas lancé : après frame-L4, frame-demande-image (mêmes fichiers) et frame-L6b ; avant pres

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `frame-calage-images` (neuf, 2026-11-30)
- **Design** : `002-boucle-d-image/004-point-de-service-et-publication.md` A21.42
- **Fichiers accordés en plus de la ligne du design** : `crates/t3dd_frame/src/pacing/**` (le nœud de l'image de chaque étage appelle la cadence), `src/conductor/**` (l'ancre suit les instants d'image du maître de phase, le lot en `Urgent`)
- **État** : **pas lancé** : après `frame-L4`, `frame-demande-image` (mêmes fichiers) et `frame-L6b` ; avant `presentation-L2` ; **hors du chemin de la première fenêtre** (sans calage, l'image se lisse quand même avec le retard mesuré) ; **à juger par ce lot** (notés au second tour de relecture de `frame-L4`, sans chemin réel aujourd'hui) : hors d'un fondu, l'image peut reculer si le retard monte de plus d'une période d'image entre deux images (réglages du retard à leurs bornes) ; la tenue d'un fondu n'a pas d'autre sortie que le rattrapage si le temps simulé recule

## Ce que la spec 401 écrit avant ce lot

La part de l'image qui prend le retard mesuré passe à `present-consommateurs` (PC.5 de la présentation, 2026-12-21, à
valider). Ce lot garde la cadence de l'écran, le verrouillage de phase et l'événement `frame.cadence_changed`.

Les trois essais de A21.42 existent déjà pour la décision et le placement (issue 44). Ce lot les étend au conducteur.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
