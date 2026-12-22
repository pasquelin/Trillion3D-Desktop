# Travailler avec des agents

> Source de vérité pour tout agent, quel que soit l'outil qui le lance.
> Les rôles : `.claude/agents/<role>.md` (fiche courte) et `18-details-des-roles.md` (détail).
> Les modèles : `CLAUDE.md`. Les places : `docs/regles/19-conduire-le-travail.md`. Les règles communes : `AGENTS.md`.

## Ce que tout agent lit avant d'agir

1. `AGENTS.md`.
2. `docs/specs/A-FAIRE-DANS-L-ORDRE.md` : où en est le projet, quelles portes sont ouvertes.
3. Le brief de son chantier : `docs/specs/P#-…/000-presentation-du-chantier/001-chantier-….md`.
4. La fiche de son rôle : `.claude/agents/<role>.md`.

Lire le source de l'app de référence donne des obligations (DEC-017) : lis puis referme, ne fais jamais pareil, n'emprunte aucun nom, reporte dans la spec ce que tu as appris (`01-lire-specifier-concevoir.md`, §4).

## Le déroulé d'un chantier

```
 étude ──► specs relues ──► designs ──► conformité ──► STOP ──► lots de code ──► relectures ──► mesures ──► rapport ──► STOP
```

| Étape | Qui | Entrée | Sortie | Parallèle ? |
|-------|-----|--------|--------|:---:|
| 0. Étudier l'état de l'art (DEC-140) | recherche | brief du chantier, décisions | `NNN-etude-<sujet>.md` dans le dossier de la spec | non : une étude à la fois, environ 90 recherches web (DEC-164) |
| 1. Relire les specs, lever les `[à vérifier]` décisifs | lecteur-spec | specs, trace locale | specs précisées dans leur texte | oui, une spec par agent |
| 2. Rédiger les designs | architecte | specs, règles, brief | design `BROUILLON` dans le dossier de la spec | oui, un design par agent |
| 3. Relire | conformité | designs | remarques, puis statut `SOUMIS` | oui |
| 4. **STOP-design** | mainteneur, ou l'agent qui conduit par délégation (`docs/regles/19-conduire-le-travail.md`) | designs soumis | bloc « Validation » rempli | — |
| 5. Implémenter | implémenteur | design `VALIDÉ`, un lot | code, tests, exemple, committés sur la branche du lot | oui, un lot par agent, un arbre chacun |
| 5 bis. Relecture complète (DEC-078) | celui qui a lancé l'implémenteur, avec des relecteurs qui n'ont rien écrit | branche du lot | corrections committées par l'implémenteur, compte rendu | oui, une par lot |
| 6. Relire le code | conformité | branche du lot, après la relecture complète | remarques | oui |
| 6 bis. Fusionner | celui qui conduit, sans attendre de demande (DEC-079) | lots relus | `develop` à jour, contrôles repassés | un lot à la fois |
| 7. Mesurer | mesures | code fusionné | bancs, résultats JSON | non : une mesure à la fois |
| 8. Rapport | mesures | résultats | `rapport.md` dans le dossier du chantier | — |
| 9. **STOP-chantier** | mainteneur | rapport | accord pour le chantier suivant | — |

## La relecture complète d'une livraison

Toute livraison de code passe par une relecture complète avant le mainteneur (DEC-078). Une livraison est ce qu'un agent rend fini et qui contient du code : un lot, un banc, un outil. La conformité relit une spec, un design ou un rapport.

- **Ce que c'est.** Trois lectures du seul code de la livraison, par des agents qui n'en ont rien écrit : nettoyage (doublons, code mort, travail inutile), recherche de bugs, mémoire et ressources jamais rendues. Corrige les défauts réels à leur cause. Fais relire les corrections, jusqu'à un tour sans défaut réel. Note un cas qui n'existe que sur le papier, ne le corrige pas.
- **Après trois tours (DEC-243).** Les trois premiers tours sont complets. Ensuite, seul un défaut qui donne un résultat faux, un plantage ou un coût pendant le jeu relance un tour complet par un agent neuf. L'auteur corrige quand même un défaut faible (coût hors du jeu, message incomplet, compteur, doublon, texte). Celui qui conduit relit lui-même cette correction.
- **Les performances d'abord (DEC-080).** Un défaut de performance (travail inutile, allocation ou copie évitable sur un chemin chaud, contention, mauvaise disposition des données) est un défaut réel : corrige-le, ne le note pas. Applique toute optimisation trouvée. Mesure un gain annoncé par une commande rejouable ; sinon écris « non mesuré ».
- **Qui la lance.** Celui qui a lancé l'auteur, jamais l'auteur. Avec Claude Code : le skill `/full-review`, dans l'arbre du lot, avec pour départ le commit de `develop` d'où le lot est parti. Hors de Claude Code (OpenCode, par exemple), ce skill ne tourne pas : celui qui conduit s'arrête sur la livraison, prévient le mainteneur et lui donne le texte à coller dans Claude Code (DEC-121).
- **Quand.** Après le message de livraison de l'auteur, avant la conformité : la conformité lit ainsi le code final. Elle s'y ajoute.
- **Les corrections d'un lot** restent dans les fichiers du lot. L'implémenteur les vérifie, repasse les contrôles et les committe sur la branche du lot (DEC-062). Une correction qui ferait dévier du design ne s'applique pas : l'agent écrit la précision dans le texte du design, et la conformité la relit.
- **Un banc** est relu avant la publication de ses chiffres. Relance un banc que la relecture corrige ; ne publie pas un chiffre d'un banc corrigé depuis.
- **Le compte rendu** accompagne la livraison : corrigé, cas rares notés, non vérifié.
- La relecture ne fusionne rien. Elle pousse seulement la branche du lot, pour son contrôle sur GitHub. La fusion vient après, par celui qui conduit (DEC-079), qui pousse ensuite `develop` (DEC-085, DEC-089).

## Règles de parallélisme

- **Un fichier, un propriétaire.** Deux agents ne modifient jamais le même fichier en même temps. Le design fixe les fichiers de chaque lot (« Découpage en lots »). Un agent qui a besoin d'un changement dans le lot d'un autre le demande.
- **Un lot, un arbre de travail git, une branche** (DEC-062). L'implémenteur committe sur la branche de son lot ; il ne touche ni `develop`, ni `main`, ni le dossier principal. Avec Claude Code, lance `implementeur` avec l'isolation par arbre de travail : sinon les contrôles d'un agent échouent sur le code en cours d'un autre.
- **Un arbre part du dernier commit de `develop`** (DEC-089). Committe sur `develop` le design validé et tout ce dont un lot dépend avant le lancement (DEC-079). Un lot qui dépend d'un autre attend sa fusion.
- **Un lot indépendant n'attend pas la relecture du précédent** (DEC-082) : il part du dernier `develop`. Les lots se fusionnent dans l'ordre. Si deux lots inscrivent chacun quelque chose au même endroit du workspace (liste des membres, `Cargo.lock`), celui qui conduit raccorde ces inscriptions à la fusion, et rien d'autre.
- **Chaque arbre a son dossier de build** : le premier build d'un lot est à froid.
- **La fusion attend les relectures, pas le mainteneur** (DEC-079, DEC-089) : relecture complète, conformité, contrôles dans l'arbre du lot. Celui qui conduit fusionne alors, repasse les contrôles sur `develop`, met à jour `docs/specs/A-FAIRE-DANS-L-ORDRE.md`. Un seul agent fusionne, un lot à la fois. Un lot fusionné perd son arbre, ses `target/` et sa branche locale (DEC-131). Pour `main` et la CI : `docs/regles/19-conduire-le-travail.md`, « Rappels du conducteur ».
- **Les mesures ne se parallélisent pas** : deux bancs simultanés se faussent.
- **`docs/specs/A-FAIRE-DANS-L-ORDRE.md` : un seul agent à la fois le modifie**, à la fin de son étape, jamais dans un arbre de lot. L'implémenteur rend sa mise à jour dans son message.
- **Nombre d'agents** : voir `docs/regles/19-conduire-le-travail.md` (DEC-310). Un sous-agent qui en lance un autre compte pour autant.

## Ce qu'un agent ne fait jamais, en plus de `AGENTS.md`

- Enchaîner sur le chantier suivant.
- Nommer ou citer l'app de référence dans le moteur : code, fichiers, commandes, messages.
- Laisser une limite du web brider le moteur natif, ou reprendre un nom de Trillion3D parce qu'il existe là-bas (DEC-060).
- Ajouter une dépendance absente d'un design, ou dont la licence n'est pas dans la liste blanche de `deny.toml` (DEC-061).
- Ajouter une action sans sa commande.
- Publier un chiffre sans banc, sans commande et sans commit.
- Lancer l'app de référence pendant qu'un banc tourne ; rapporter dans le dépôt un nom, une capture ou un fichier de l'app de référence. Seule exception : les images de nos scènes de comparaison rendues par elle, publiées par les bancs `cmp-*` et les rapports.

## Rendre la main

Tout agent termine par un message court :

- ce qui est fait, fichier par fichier ;
- ce qui ne l'est pas, et pourquoi ;
- les contrôles lancés et leur résultat (`tools/check.sh`, étape par étape) ;
- les écarts, doutes et questions pour le mainteneur ;
- pour une livraison de code, le compte rendu de sa relecture complète (DEC-078), rendu par celui qui l'a lancée ;
- la mise à jour de `docs/specs/A-FAIRE-DANS-L-ORDRE.md` : faite, pour l'agent qui en a la charge ; proposée dans le message, pour un implémenteur.

Absence du mainteneur (DEC-090) et questionnaire (DEC-088) : `AGENTS.md` et `docs/regles/19-conduire-le-travail.md`. Écris le choix dans la spec du sujet et dans le rapport du chantier.

## Consignes de lancement

Textes à donner tels quels. Remplace ce qui est entre chevrons. Chaque consigne d'un agent qui code nomme la spec, l'étude et le design de son sujet (DEC-260), et demande de vérifier sur internet la meilleure technique (DEC-313).

### Étudier l'état de l'art d'un sujet

> Tu es l'agent de recherche de Trillion3D Desktop. Lis `AGENTS.md` et `.claude/agents/recherche.md`. Écris l'étude dans `docs/specs/P#-…/NNN-<sujet>/NNN-etude-<sujet>.md` : l'état de l'art sur internet, ce qui fera de nous les meilleurs, ce que les designs écrits doivent prévoir, où le reste se range dans le plan, les bancs de préparation, ce qui n'est pas vérifié. N'écris rien d'autre, ne lance ni cargo ni banc.

### Relire ou compléter une spec

> Tu es lecteur-spec de Trillion3D Desktop. Lis `AGENTS.md`, puis `.claude/agents/lecteur-spec.md`. Reprends la spec `docs/specs/P#-…/NNN-<sujet>/` et sa trace locale `.ue-ref/lecture/<systeme>.md`. Lève : <liste des `[à vérifier]` ou questions de l'architecte>. Écris les précisions dans le texte de la spec, et mets à jour la trace. N'écris rien d'autre.

### Rédiger un design

> Tu es architecte de Trillion3D Desktop. Lis `AGENTS.md`, `docs/specs/A-FAIRE-DANS-L-ORDRE.md`, `docs/specs/P#-…/000-presentation-du-chantier/001-chantier-….md` et `.claude/agents/architecte.md`. Rédige le design dans `docs/specs/P#-…/NNN-<systeme>/` (fichier `*-sommaire-et-validation.md` et ses parties) selon `docs/regles/gabarits/design.md`, à partir des specs <liste>. Arrête-toi au statut `BROUILLON`. Pas de code, aucune validation.

### Relire un design ou une spec

> Tu es agent de conformité de Trillion3D Desktop. Lis `AGENTS.md` et `.claude/agents/conformite.md`. Relis `<fichier>`. Rends la liste des écarts, du plus grave au moins grave, avec la ligne. Ne corrige rien.

### Implémenter un lot

> Tu es implémenteur de Trillion3D Desktop. Lis `AGENTS.md`, `docs/specs/A-FAIRE-DANS-L-ORDRE.md` et `.claude/agents/implementeur.md`. Le design de la spec `docs/specs/P#-…/NNN-<systeme>/` est `VALIDÉ`. Travaille dans ton arbre de travail git, sur la branche `lot/<P#>-<systeme>-<L#>` ; committe-y ; ni `develop` ni `main`, aucun push. Implémente le lot <L#> : seulement les fichiers qu'il possède. Si le design est incomplet ou faux, arrête-toi et dis-le.

### Reprendre les corrections d'une relecture complète

> La relecture complète de ton lot (DEC-078) a modifié des fichiers dans ton arbre, sans committer : <liste, `fichier:ligne` et raison>. Relis chaque correction. Si l'une casse le design ou le brief, retire-la et dis pourquoi. Repasse `tools/check.sh --lot`, puis committe sur la branche de ton lot ; ni `develop` ni `main`, aucun push.

### Mesurer et rapporter

> Tu es agent de mesures de Trillion3D Desktop. Lis `AGENTS.md`, `docs/specs/P#-…/000-presentation-du-chantier/001-chantier-….md` et `.claude/agents/mesures.md`. Lance les bancs du chantier <P#> sur la machine de mesure, un à la fois, et rédige `rapport.md` dans `docs/specs/P#-…/000-presentation-du-chantier/` selon le gabarit. Un critère non mesuré s'écrit « non mesuré ».
