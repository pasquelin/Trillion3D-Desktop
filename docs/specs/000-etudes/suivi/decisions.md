# Décisions et questions ouvertes

> Journal des décisions qui précisent ou amendent `docs/regles/00-brief.md`. Une décision du
> mainteneur l'emporte sur le brief ; une décision « de préparation » est un choix par défaut
> que le mainteneur peut renverser.
>
> **Ce fichier est court : une ligne par décision, ce qu'elle décide et où elle s'applique.**
> Le texte intégral (justification, citations, historique, effets détaillés) de chaque décision,
> et celui des décisions remplacées, est dans `docs/specs/000-etudes/suivi/decisions-archive.md`, qui ne se lit
> qu'au besoin.
> « DEC-xxx : remplacée par DEC-yyy » : seule la décision citée vaut. Les numéros ne changent
> jamais et ne sont pas réutilisés.

## Décisions du mainteneur

Les décisions numérotées sont rangées par époque dans `docs/specs/000-etudes/suivi/decisions/` (texte intact, une ligne par décision) ; pour une décision connue par son numéro : `grep -rn "DEC-123" docs/specs/000-etudes/suivi/decisions/`. Une décision neuve s'écrit dans la dernière partie (celle de l'époque en cours) et en entier dans `decisions-archive.md`.

| Partie | Lignes | Numéros | Sections |
|---|---|---|---|
| [01-cadre-du-projet-2026-11-16.md](decisions/01-cadre-du-projet-2026-11-16.md) | 127 | DEC-001 à DEC-106, 102 décisions | Cadre du projet (2026-11-16) ; l'app de référence : une référence, jamais un modèle ; Les règles du moteur ; Plateformes ; Périmètre ; Trillion3D ; Organisation ; Seconde et troisième revues de préparation ; Au lancement de P0 et conduite du chantier ; À la porte de P0 et au lancement de P1 (2026-11-17) |
| [02-a-la-porte-des-designs-de-p1-202.md](decisions/02-a-la-porte-des-designs-de-p1-202.md) | 47 | DEC-107 à DEC-147, 41 décisions | À la porte des designs de P1 (2026-11-17) |
| [03-regle-d-or-et-revue-de-recherche.md](decisions/03-regle-d-or-et-revue-de-recherche.md) | 77 | DEC-148 à DEC-218, 71 décisions | Règle d'or et revue de recherche (2026-11-18) |
| [04-le-2026-11-19-au-2026-11-30-p1-p.md](decisions/04-le-2026-11-19-au-2026-11-30-p1-p.md) | 71 | DEC-219 à DEC-283, 65 décisions | Le 2026-11-19 au 2026-11-30 : P1, premiers lots |
| [05-decembre-2026.md](decisions/05-decembre-2026.md) | 44 | DEC-284 à DEC-321, 38 décisions | Décembre 2026 |

## Décisions de préparation

Aucune en attente : toutes ont été confirmées ou remplacées par le mainteneur.

## Décisions renversées ou remplacées (hors des tables ci-dessus)

- DEC-011 : renversée par DEC-017.
- DEC-007 : renversée par DEC-059.
- DEC-008 : renversée par DEC-058.
- DEC-054 : remplacée par DEC-060 (fermait O-16).
- DEC-114, DEC-128 : pas renversées, elles se lisent avec DEC-130.

## Questions ouvertes

- **O-18** : qualité d'image (C-11) : quelle mesure d'écart perceptuel et quelle mesure de stabilité d'une image à l'autre, et quelle référence si le rendu hors temps réel de l'app de référence ne tourne pas sur la machine de mesure. Bloque la porte de `image-finale.md` (P3c) ; la référence s'essaie en P2. Principe : DEC-069 ; calendrier : DEC-074 ; référence : DEC-075 ; l'écart du moteur doit être plus faible que celui de l'app de référence. Détail : archive.

La question de l'étude de géométrie de Trillion3D (quelle part de ses crates reprendre) est close par DEC-071. Les questions O-1 à O-17 sont closes : chacune est devenue une décision (O-8 fermée par DEC-046, remplacée par DEC-084 ; O-16 fermée par DEC-054, remplacée par DEC-060 ; O-3 par DEC-170, DEC-182, DEC-139 ; O-17 par DEC-185). Les numéros ne sont pas réutilisés.

## Comment ajouter une décision

Une décision neuve s'écrit **courte ici** (une ligne : son numéro, ce qu'elle décide en une ou deux phrases, où elle s'applique, « Détail : archive ») et **en entier dans `docs/specs/000-etudes/suivi/decisions-archive.md`** (justification, mots du mainteneur, effets, historique). Si elle remplace une décision, la ligne de l'ancienne devient « DEC-xxx : remplacée par DEC-yyy » et son texte intégral reste dans l'archive. Si la décision amende le brief, l'indiquer aussi en tête de `docs/regles/00-brief.md` et corriger les règles concernées. Une question tranchée quitte la liste des questions ouvertes et devient une décision. Les numéros ne sont jamais réutilisés. La ligne neuve se range dans la dernière partie de `docs/specs/000-etudes/suivi/decisions/` (celle de l'époque en cours).
