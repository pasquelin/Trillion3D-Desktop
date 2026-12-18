# Étude R&D : la physique d'un jeu à 120 images par seconde — partie 1/6
Index : [etude-physique.md](002-etudes-etude-physique.md)

## 1. Ce qui est décidé, et la question que l'étude tranche

**Décidé.** Le monde d'un nouveau jeu avance 120 fois par seconde (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`,
DEC-116) : à 120 images par seconde, une image dure 8,33 ms, et la physique en prend une
part **[inférence]**. La machine du mainteneur n'est pas une référence (DEC-148) ; aucune
fonction n'est absente, un chemin qui manque de matériel est écrit et bloqué, visible
(DEC-142). Tout est multijoueur par défaut : un serveur fait foi, le client prédit puis revient
en arrière et resimule (DEC-136) ; le calcul identique sur toutes les machines reste une option
(`math.deterministic`), pas le défaut, et DEC-172 retient « même binaire, même machine » par
défaut. Les positions du monde sont en `f64` ordinaire, avec les seules maths de `t3dd_math`
dans les systèmes prédits (DEC-154, T-ECS-6). Les PNJ arrivent en P6d (DEC-170) et demandent des
requêtes de scène en lots et un contrôleur léger (T-IA-7). Un ragdoll actif à nous est prévu en
P6b (DEC-133, DEC-134). Le choix de P5 : Jolt, branché sur notre ordonnanceur, mesuré d'abord
contre PhysX 5 et Rapier (DEC-134). Les licences sont permissives seulement : MIT, Apache-2.0,
BSD-2/3, ISC, Zlib, BSL-1.0, CC0, Unicode (`deny.toml`, DEC-061). Tout ce qui est écrit en C ou
C++ demande une crate-frontière autorisée à la main (DEC-042, DEC-083, DEC-086).

**La question de cette étude.** Quelle est la meilleure solution connue pour tenir 120 images
par seconde avec des mondes très physiques et crédibles, sur toutes les machines, et que doit
changer le brief de P5 (et ceux qui l'entourent) pour l'atteindre ? Elle porte sur : les
solveurs, la détection de collision, le déterminisme et le retour en arrière, le parallélisme
(processeur et carte graphique), le personnage, les véhicules, la destruction, le tissu et les
corps mous, les fluides, le ragdoll, les requêtes en lots et le débogage.

**Un fait nouveau pour le banc de P5.** Le brief compare Jolt, PhysX 5 et Rapier. Il manque un
concurrent qui existe depuis juillet 2026 : **Box3D**, le moteur 3D d'Erin Catto (l'auteur de
Box2D), licence MIT, C17, solveur « Soft Step », annoncé avec le déterminisme entre
plates-formes **[source : dépôt de Box3D et article de GameFromScratch du 2026-07-06]** (voir 2.1).
Je propose de l'ajouter au banc.

