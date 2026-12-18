# Demande de bancs préparatoires — design `core.md` (P1)

Auteur : l'architecte de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, le 2026-11-17 (mise à jour à la quatrième
passe du design ; le 2026-11-18, après la mesure de `prep-memoire` : version de Rust fixée par
DEC-118 et suite demandée, en fin de page). Versée à `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/007-bancs-preparatoires-core.md`. Pour l'agent de
mesures (rôle `mesures`, modèle `opus` pour écrire le banc). Chaque question ci-dessous
tranche un choix du design, qui reprend sa règle en une phrase (§12 de `core.md`, table
« Chaque choix qu'un banc tranche »). Règles : `docs/regles/03-techniques-de-pointe.md`
(« Mesurer avant la porte »), `docs/regles/05-criteres-chiffres.md`, `bench/README.md`,
`docs/regles/gabarits/banc.md`.

**Lecture selon DEC-130 (2026-11-18).** Plus aucun seuil relatif ne protège l'option en
place : entre deux options mesurées, celle qui est plus rapide au-delà du bruit de DEC-103 est
prise, quelle que soit la taille du gain ; un écart dans le bruit garde l'option en place et se
remesure ; quand chacune gagne sur un point, on cherche à combiner avant de choisir. Les
règles ci-dessous qui disaient « au moins 10 % », « à 10 % près », « au moins 20 % » ou « au
moins 2 fois » (Q-M4, Q-A2, Q-B1, Q-C1, Q-C2, Q-D1, Q-G1 ; Q-M1 se lisait déjà hors du
bruit, DEC-122) se lisent ainsi : depuis la passe de cohérence du 2026-11-19, chacune est **écrite**
selon DEC-130, et son seuil d'origine n'y est plus cité que comme retiré. Les budgets absolus
ne changent pas : 90 % rendus (Q-A3, Q-A3 bis), 90 % et 10 % de Q-A4, 100 µs par lecture
(Q-D2). Aucun verdict déjà rendu ne change (`core.md` §12). Les questions 10 à 12 de `core.md`
sont répondues (DEC-129) : la suite, en fin de page, en tient compte.

Deux bancs préparatoires, indépendants, lancés l'un après l'autre (un seul banc à la fois) ;
depuis la seconde passe du design (2026-11-18), un troisième et trois compléments, décrits en fin
de page (« Seconde passe ») :

| Banc proposé | Tranche | Priorité |
|--------------|---------|:---:|
| `bench/prep-maths/` | ce qu'il y a sous `t3dd_math` (glam, la bibliothèque de maths de Trillion3D) et la place du SIMD portable (`wide`) ; **seconde passe** : complément B5, `fearless_simd` face à `wide` | 1 |
| `bench/prep-memoire/` | allocateur global, arènes de tâche, pools, horloge, lecture de la pression, allocateur de comptage, tables, journal : ce que le Rust sûr et les bibliothèques éprouvées coûtent ; **seconde passe** : compléments B1 (mimalloc récent) et B3 (gros blocs directs) | 1 (parties A, B, C, G), 2 (D, E, F) |
| `bench/prep-temps-rationnel/` (**seconde passe**, neuf) | coût de la cadence rationnelle, dérive sur 24 h, aller-retour du code temporel (DEC-181) | 1 |

Seul macOS est mesuré (machine de mesure) : les lectures de la machine sous Linux et
Windows que le design conçoit ne sont pas dans ces bancs.

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-contraintes-communes.md](008-bancs-preparatoires-contraintes-communes.md) | 295 | Contraintes communes … Complément 2 — Q-A3 bis : ce que rend une purge provoquée, et ce qu'elle coûte (question 11) |
| [02-seconde-passe-2026-11-18-un-banc-neu.md](009-bancs-preparatoires-seconde-passe-2026-11-18-un-banc-neu.md) | 231 | Seconde passe (2026-11-18) : un banc neuf et trois compléments … Questions ouvertes de la seconde passe (core.md) |
