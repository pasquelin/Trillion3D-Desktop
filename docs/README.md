# Documentation

Tout est en français. Le code, lui, est en anglais.

## Ordre d'autorité

Quand deux documents se contredisent, le plus haut l'emporte :

1. les décisions du mainteneur, dans `plan/decisions.md` ;
2. le brief, `00-brief.md` ;
3. les règles, `regles/` ;
4. le plan et les briefs de chantier, `plan/` ;
5. les designs validés, `design/` ;
6. les specs, `specs/` : elles décrivent de l'app de référence, elles ne prescrivent rien.

## Les règles

| Fichier | Contenu |
|---------|---------|
| `regles/01-lire-specifier-concevoir.md` | **Règle n°1.** Le cycle, la provenance, nos noms, qui lit le source, les portes STOP |
| `regles/02-defauts-a-eviter.md` | **Règle n°2.** Les seize défauts D1–D16 |
| `regles/03-techniques-de-pointe.md` | Le catalogue des techniques, leur niveau, leur statut sur la machine de référence |
| `regles/04-stack-imposee.md` | Les dépendances imposées, le tout-Rust, les licences admises, les interdits |
| `regles/05-criteres-chiffres.md` | Les critères, leurs seuils, les règles de mesure |
| `regles/06-methode-lecture-ue.md` | Comment lire le source de l'app de référence, et quand le lancer pour l'observer |
| `regles/07-conventions-rust.md` | Les conventions de code |
| `regles/08-machine-de-reference.md` | La machine, et ce que ce choix change |
| `regles/09-tout-pilotable.md` | **Règle n°3.** Terminal, MCP, UTCP |
| `regles/10-tout-reglable.md` | **Règle n°4.** Rien en dur : toute valeur a un défaut et se modifie |
| `regles/11-trillion3d.md` | Trillion3D : la cible de l'export web et une source de notions, jamais un plafond ni une source de noms |

## Le plan

| Fichier | Contenu |
|---------|---------|
| `plan/ETAT.md` | Où en est le projet : à lire avant d'agir, à tenir à jour |
| `plan/plan-action.md` | La ligne de conduite, les chantiers, les prochaines actions |
| `plan/decisions.md` | Les décisions et les questions ouvertes (une ligne chacune) |
| `plan/decisions-archive.md` | Le texte intégral des décisions, remplacées comprises (ne se lit qu'au besoin) |
| `plan/risques.md` | Le registre des risques |
| `plan/carte-lecture-ue.md` | Quels modules de l'app de référence lire pour quel chantier |
| `plan/P0-squelette.md` … `plan/P10-rendu-avance.md` | Un brief par chantier : P0 à P10, plus P3b, P3c, P6b et P8b |

## Les agents

| Fichier | Contenu |
|---------|---------|
| `agents/README.md` | Les rôles, le déroulé d'un chantier, les consignes de lancement |
| `agents/lecteur-spec.md` | Lire l'app de référence et écrire une spec ; lire Trillion3D et écrire une étude |
| `agents/architecte.md` | Écrire un design |
| `agents/implementeur.md` | Coder un lot validé |
| `agents/mesures.md` | Mesurer et rapporter |
| `agents/conformite.md` | Relire face aux règles |

## Les livrables

Tout ce dossier, sauf `help/`, est de la documentation de développement : en français,
provisoire, supprimée quand le travail sera fait (DEC-059). Seule la documentation
technique, dans `help/`, restera ; elle est rangée par langue (`help/en/` d'abord, la référence) et sera traduite.

| Dossier | Contenu | État |
|---------|---------|------|
| `gabarits/` | Les plans imposés : spec, design, rapport, banc | prêts |
| `specs/` | Ce que fait l'app de référence : 27 specs, plus un index et le chapeau de P1 | brouillons, relus par agents |
| `references/` | Ce que fait Trillion3D : 9 études, qui donnent des notions et décrivent la cible web | brouillons, relus par agents |
| `design/` | L'architecture Rust | à écrire |
| `rapports/` | Un rapport par chantier | à venir |
| `architecture/` | Le découpage en crates | provisoire |
| `help/` | La documentation technique du moteur, rangée par langue (`en/` d'abord) ; sert l'espace d'aide l'application (DEC-309) | écrite sujet par sujet, quand il est fini |

## Identifiants

Les documents se citent par identifiants stables.

| Préfixe | Sens | Défini dans |
|---------|------|-------------|
| `D1`–`D16` | défaut de l'app de référence à ne pas reproduire | `regles/02` |
| `T-…` | technique de pointe | `regles/03` |
| `C-…`, `C-S…`, `CMP-…` | critère chiffré, critère SHOULD, scène de comparaison | `regles/05` |
| `PIL-…` | exigence de pilotage | `regles/09` |
| `REG-…` | exigence de réglage | `regles/10` |
| `T3D-…` | obligation envers Trillion3D | `regles/11` |
| `DEC-…`, `O-…` | décision, question ouverte | `plan/decisions.md` |
| `R-…` | risque | `plan/risques.md` |
| `P0`–`P10`, `P3b`, `P3c`, `P6b`, `P8b` | chantier | `plan/` |
| `XXX-F…` | défaut relevé par une spec | la spec |
| `EX-…`, `Q-…`, `INV-…`, `CL-…` | exigence, question, invariant, cas limite d'une spec | la spec |
