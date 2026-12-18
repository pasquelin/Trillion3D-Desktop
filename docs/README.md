# Documentation

Tout est en français, sauf `help/` (anglais, c'est la référence). Le code, lui, est en anglais.

## Les trois dossiers

| Dossier | Ce qu'il contient |
|---------|-------------------|
| `help/` | La documentation technique du moteur, rangée par langue (`help/en/` d'abord). Elle sert l'aide de l'application et reste à la fin. |
| `regles/` | Les règles (`00-brief.md` à `12-lancer-les-agents.md`), les décisions (`13-decisions.md`, une ligne chacune ; texte complet dans `14-decisions-texte-complet.md`), le plan (`15-plan-d-action.md`), le découpage en crates (`16-decoupage-en-crates.md`) et les gabarits (`gabarits/` : spec, design, rapport, banc). |
| `specs/` | Le travail, chantier par chantier. Provisoire : tout sauf `help/` est supprimé quand le travail est fait. |

## Par où commencer

Lis `specs/A-FAIRE-DANS-L-ORDRE.md` : c'est la seule liste d'ordre. Une case par dossier de spec ; on prend la première case non cochée.

## La forme d'un dossier de spec

`specs/P<n>-<chantier>/NNN-<sujet>/` : seulement des fichiers `NNN-….md` (la spec ; tant qu'elle n'est pas écrite, l'étude qui servira à l'écrire) et `rapport.md` quand c'est fait. Les numéros ont trois chiffres et sont uniques dans tout `specs/`.
Exemple : `specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`.
Chaque chantier a aussi un dossier `000-presentation-du-chantier/` (son brief et, pour P1 et P2, la table des lots).

## Les agents

Leurs rôles sont dans `.claude/agents/` (recherche, lecteur-spec, architecte, implémenteur, conformité, mesures) ; leur lancement est décrit dans `regles/12-lancer-les-agents.md`.

## Identifiants

Les documents se citent par identifiants stables.

| Préfixe | Sens | Défini dans |
|---------|------|-------------|
| `D1`–`D16` | défaut de l'app de référence à ne pas reproduire | `regles/02-defauts-a-eviter.md` |
| `T-…` | technique de pointe | `regles/03-techniques-de-pointe/00-sommaire.md` |
| `C-…`, `C-S…`, `CMP-…` | critère chiffré, critère SHOULD, scène de comparaison | `regles/05-criteres-chiffres.md` |
| `PIL-…` | exigence de pilotage | `regles/09-tout-pilotable.md` |
| `REG-…` | exigence de réglage | `regles/10-tout-reglable.md` |
| `T3D-…` | obligation envers Trillion3D | `regles/11-trillion3d.md` |
| `DEC-…`, `O-…` | décision, question ouverte | `regles/13-decisions.md` |
| `P0`–`P11`, `P3b`, `P3c`, `P6b`… | chantier | `regles/15-plan-d-action.md` |
| `EX-…`, `Q-…`, `INV-…`, `CL-…` | exigence, question, invariant, cas limite d'une spec | la spec |
