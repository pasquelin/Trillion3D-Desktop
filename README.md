# Trillion3D Desktop

Moteur de jeu en Rust, conçu pour être plus rapide, plus fluide et à plus faible latence
que l'app de référence. Le source de l'app de référence est une base d'étude et un point de comparaison :
on le lit pour comprendre comment mieux faire, on ne fait jamais pareil, et rien dans le
moteur ne porte un de ses noms. Ce que l'app de référence atteint est le minimum : le moteur doit
rendre plus d'images par seconde que lui, pour une image plus belle. Trillion3D, le moteur
web du mainteneur, est la cible de l'export web, comme le serait une autre plateforme, et
une source de notions : le moteur natif vise bien plus haut et garde ses propres noms.

## État

**Préparation terminée et relue, aucun chantier commencé.** Le dépôt contient les règles,
le plan en quinze chantiers, 27 specs de lecture de l'app de référence, 9 études de Trillion3D et un
workspace de 62 crates vides. Il ne contient encore aucune logique. Détail : [`docs/specs/000-etudes/suivi/ETAT.md`](docs/specs/000-etudes/suivi/ETAT.md).

## Quatre règles

1. **Lire, spécifier, concevoir — jamais traduire, jamais pareil.** Lecture → spec →
   design → STOP → code → mesures → rapport.
2. **Toujours mieux que l'app de référence** : les seize défauts D1 à D16 évités, et une mesure qui
   le montre.
3. **Tout est pilotable** : terminal, MCP, UTCP.
4. **Tout est réglable** : rien n'est en dur, toute valeur a un défaut et se modifie.

Et une contrainte de langage : tout s'écrit en Rust, y compris les jeux. Ni Blueprint, ni
script visuel, ni C++. Seuls les shaders peuvent s'écrire en Slang.

Un jeu est livré en code machine, sans source ni script ; le moteur reste en dépôt
privé. L'éditeur naît dès que le renderer existe, et grandit avec le moteur.

## Par où commencer

| Tu es… | Lis |
|--------|-----|
| le mainteneur | [`docs/specs/000-etudes/suivi/plan-action.md`](docs/specs/000-etudes/suivi/plan-action.md), puis [`docs/specs/000-etudes/suivi/decisions.md`](docs/specs/000-etudes/suivi/decisions.md) |
| un agent | [`AGENTS.md`](AGENTS.md), puis [`docs/specs/000-etudes/suivi/ETAT.md`](docs/specs/000-etudes/suivi/ETAT.md) |
| curieux du projet | [`docs/regles/00-brief.md`](docs/regles/00-brief.md) |

## Arborescence

```
AGENTS.md, CLAUDE.md     règles pour les agents
Cargo.toml               workspace : profils, lints, stack imposée
crates/                  62 crates vides, préfixe t3dd_
docs/
  00-brief.md            le brief d'origine : document d'autorité
  regles/                les règles, numérotées
  plan/                  plan d'action, état, décisions, risques, un brief par chantier
  agents/                un brief par rôle d'agent
  gabarits/              spec, design, rapport, banc
  specs/                 ce que fait l'app de référence, système par système
  references/            ce que fait Trillion3D : la cible web, et des notions
  help/                  la documentation technique, rangée par langue (en/ d'abord)
  design/                l'architecture Rust — à écrire, chantier par chantier
  rapports/              un rapport par chantier — à venir
  architecture/          découpage en crates
bench/                   bancs reproductibles
examples/                un exemple exécutable par chantier
tools/                   contrôle de conformité, générateurs
.claude/                 sous-agents et commandes Claude Code
.github/workflows/       CI
```

## Commandes

```
tools/check.sh                       # tous les contrôles d'un lot : ceux de la CI, sauf ce qui ne tourne que nommé
tools/check.sh --help                # les étapes et leurs commandes
tools/check.sh <étape>...            # une ou plusieurs étapes (fmt, clippy, test, conformity, deny…)
tools/check.sh --cargo-deny-install  # la commande qui installe la version épinglée de cargo-deny
```

`tools/check.sh` doit passer avant de rendre la main ; la CI appelle les mêmes étapes, à chaque porte (DEC-089).

## Machine de référence

MacBook Pro M2 Max, macOS, Metal. Toutes les mesures s'y font ; ce qui n'y est pas
exécutable est conçu sans être mesuré. Détail :
[`docs/regles/08-machine-de-reference.md`](docs/regles/08-machine-de-reference.md).
