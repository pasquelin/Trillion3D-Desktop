# Travailler avec des agents

> Source de vérité pour tout agent, quel que soit l'outil qui le lance.
> La configuration Claude Code (`.claude/`) ne fait qu'y renvoyer.

## Les six rôles

| Rôle | Fait | Ne fait jamais | Brief |
|------|------|----------------|-------|
| **recherche** | Cherche sur internet l'état de l'art d'un sujet (publications, moteurs, code ouvert, bancs publiés) et écrit une étude sourcée : ce qui fera du moteur le meilleur (DEC-140) | design, spec, code, chiffre sans source | `recherche.md` |
| **lecteur-spec** | Lit le source de l'app de référence, écrit ou amende une spec ; lit Trillion3D, écrit ou complète une étude | design, code Rust | `lecteur-spec.md` |
| **architecte** | Écrit un design à partir des specs | code Rust, validation | `architecte.md` |
| **implémenteur** | Code un lot d'un design validé, avec ses tests | dévier du design, faire comme l'app de référence | `implementeur.md` |
| **mesures** | Écrit et lance les bancs, rédige le rapport | embellir un chiffre | `mesures.md` |
| **conformité** | Relit specs, designs et code face aux règles | corriger à la place de l'auteur sans le dire | `conformite.md` |

Tout agent peut lire le source de l'app de référence, quel que soit son rôle : c'est une base d'étude
pour comprendre comment mieux faire (DEC-017). Lire donne des obligations : on lit puis
on referme, on ne fait jamais pareil, on n'emprunte aucun nom, et on reporte dans la spec
ce qu'on a appris (`docs/regles/01-lire-specifier-concevoir.md`, §4).

Modèles (DEC-084, les règles de l'éditeur web) : chaque lancement nomme le sien. `opus`
pour le code et ses relectures — implémenteur, conformité, relecteurs de la relecture
complète, mesures quand il écrit un banc —, et pour l'architecte, dont la session
principale relit et conteste le design avant la porte. `sonnet` pour la recherche —
recherche, lecteur-spec —, le travail mécanique et tout texte qu'une personne lit — mesures quand il
lance des bancs existants et rédige le rapport. `haiku` seulement pour une petite tâche
qui ne juge rien. Jamais le modèle de la session principale pour un sous-agent, donc
jamais de fork. Dans OpenCode, où un sous-agent est toujours une session neuve, `opus`
est Opus 5.5 même quand la session principale tourne sur ce modèle ; `sonnet` est
Sonnet 5.5, `haiku` Haiku 5.5 (DEC-120).

## Ce que tout agent lit avant d'agir

1. `AGENTS.md` — les règles en une page.
2. `docs/specs/A-FAIRE-DANS-L-ORDRE.md` — où en est le projet, quelles portes sont ouvertes.
3. Le brief de son chantier : `docs/specs/P#-…/000-presentation-du-chantier/001-chantier-….md`.
4. Le brief de son rôle : `.claude/agents/<role>.md`.

## Le déroulé d'un chantier

```
 étude ──► specs relues ──► designs ──► conformité ──► STOP ──► lots de code ──► relectures ──► mesures ──► rapport ──► STOP
 recherche  lecteur-spec     architecte   conformité   mainteneur  implémenteurs    complète,      mesures     mesures   mainteneur
                                                         valide       en parallèle     conformité
```

| Étape | Qui | Entrée | Sortie | Parallèle ? |
|-------|-----|--------|--------|:---:|
| 0. Étudier l'état de l'art du chantier sur internet (DEC-140) | recherche | brief du chantier, décisions | `docs/references/etude-<sujet>.md` | non : une seule étude à la fois, environ 90 recherches web (DEC-164) |
| 1. Relire les specs du chantier, compléter les lectures listées dans `ETAT.md`, lever les `[à vérifier]` décisifs | lecteur-spec | specs, trace locale | specs amendées | oui, une spec par agent |
| 2. Rédiger les designs | architecte | specs, règles, brief du chantier | `docs/design/*.md`, statut `BROUILLON` | oui, un design par agent |
| 3. Relire | conformité | designs | remarques, puis statut `SOUMIS` | oui |
| 4. **STOP-design** | mainteneur | designs soumis | bloc « Validation » rempli | — |
| 5. Implémenter | implémenteur | design `VALIDÉ`, un lot | code, tests, exemple, committés sur la branche du lot | oui, un lot par agent, chacun dans son arbre de travail |
| 5 bis. Relecture complète (DEC-078) | l'agent qui a lancé l'implémenteur, avec des relecteurs qui n'ont rien écrit du code | branche du lot | corrections committées par l'implémenteur, compte rendu | oui, une relecture par lot |
| 6. Relire le code | conformité | branche du lot, après la relecture complète | remarques | oui |
| 6 bis. Fusionner | l'agent qui conduit le chantier, sans attendre de demande (DEC-079) | lots relus : relecture complète, conformité, contrôles | `develop` à jour, contrôles repassés | un lot à la fois |
| 7. Mesurer | mesures | code fusionné | bancs, résultats JSON | non : une mesure à la fois sur la machine |
| 8. Rapport | mesures | résultats | `rapport.md` dans le dossier du chantier (`docs/specs/P#-…/000-presentation-du-chantier/`) | — |
| 9. **STOP-chantier** | mainteneur | rapport | accord pour le chantier suivant | — |

## La relecture complète d'une livraison

Toute livraison de code passe par une relecture complète avant d'être rendue au
mainteneur (DEC-078). Une livraison est ce qu'un agent rend comme fini et qui contient du
code : un lot, un banc, un outil. Une spec, un design ou un rapport n'en est pas une : la
conformité les relit.

- **Ce que c'est.** Trois lectures du seul code de la livraison, par des agents qui n'en
  ont rien écrit : le nettoyage (doublons, code mort, travail inutile), la recherche de
  bugs, la mémoire et les ressources jamais rendues. Les défauts réels sont corrigés à
  leur cause, puis les corrections sont relues à leur tour, jusqu'à un tour sans défaut
  réel. Un cas qui n'existe que sur le papier est noté, pas corrigé.
  **Après trois tours, la relecture s'allège (DEC-243)** : les trois premiers tours restent
  complets ; ensuite, seul un défaut qui donne un résultat faux, un plantage ou un coût
  pendant le jeu relance un tour complet par un agent neuf. Un défaut faible (un coût hors
  du jeu, un message incomplet, un compteur, un doublon, un texte) est quand même corrigé
  par l'auteur, et l'agent qui conduit le chantier relit lui-même cette correction.
- **Les performances d'abord** (DEC-080). Un défaut de performance — travail inutile,
  allocation ou copie évitable sur un chemin chaud, contention, mauvaise disposition des
  données — est un défaut réel : il se corrige, il ne se note pas. Une optimisation
  trouvée s'applique. Un gain annoncé se mesure par une commande rejouable ; sans mesure
  possible, il est dit non mesuré.
- **Qui la lance.** L'agent qui a lancé l'auteur du code, jamais l'auteur : celui qui a
  écrit un code est son plus mauvais relecteur. Avec Claude Code, c'est le skill
  `/full-review`, lancé dans l'arbre du lot, avec pour départ le commit de `develop` d'où le
  lot est parti. Hors de Claude Code (OpenCode, par exemple), ce skill ne tourne pas :
  l'agent qui conduit le chantier s'arrête sur la livraison, prévient le mainteneur et lui
  donne le texte à coller dans Claude Code, qui lance la relecture (DEC-121).
- **Quand.** Après le message de livraison de l'auteur, avant la relecture de conformité :
  la conformité lit ainsi le code final. Elle s'y ajoute, elle ne la remplace pas.
- **Les corrections d'un lot** restent dans les fichiers du lot. Elles reviennent à son
  implémenteur, qui les vérifie, repasse les contrôles et les committe sur la branche du
  lot (DEC-062). Une correction qui ferait dévier du design ne s'applique pas : elle
  devient une proposition d'amendement.
- **Un banc** est relu avant que ses chiffres soient publiés. Un banc que la relecture
  corrige est relancé : un chiffre sorti d'un banc corrigé depuis ne se publie pas.
- **Le compte rendu** de la relecture accompagne la livraison : ce qui a été corrigé, les
  cas rares notés, ce qui n'a pas été vérifié.
- La relecture ne pousse rien et ne fusionne rien. La fusion vient après elle, après la
  conformité et les contrôles, par l'agent qui conduit le chantier (DEC-079), qui pousse
  ensuite `develop` (DEC-085, DEC-089). Elle ne change rien aux portes.

## Règles de parallélisme

- **Un fichier, un propriétaire.** Deux agents ne modifient jamais le même fichier en même
  temps. Le design fixe les fichiers de chaque lot (section « Découpage en lots »).
- **Un lot, un arbre de travail git, une branche** (DEC-062). L'implémenteur committe sur
  la branche de son lot ; il ne touche ni à `develop`, ni à `main`, ni au dossier
  principal du dépôt. Avec Claude Code, le sous-agent `implementeur` se lance avec l'isolation par arbre de
  travail. Sans cela, les contrôles du workspace d'un agent échouent sur le code en cours
  d'un autre.
- **Un arbre part du dernier commit de `develop`** (DEC-089). Le design validé, et tout ce dont un lot
  dépend, doit y être committé avant le lancement des lots : l'agent qui conduit le
  chantier le committe (DEC-079). De même, un lot qui dépend d'un autre attend sa fusion.
- **Un lot qui ne dépend pas du précédent n'attend pas sa relecture** (DEC-082) : il
  démarre du dernier `develop` pendant que le précédent est relu et corrigé. Les lots se
  fusionnent dans l'ordre ; si deux lots inscrivent chacun quelque chose au même endroit
  du workspace (liste des membres, `Cargo.lock`), l'agent qui conduit le chantier raccorde
  ces inscriptions à la fusion, et rien d'autre.
- **Chaque arbre a son dossier de build** : le premier build d'un lot est un build à
  froid. P0 mesure ce coût et dit s'il faut un cache partagé.
- **La fusion vers `develop` attend les relectures, pas le mainteneur** (DEC-079, DEC-089) : relecture
  complète (DEC-078), relecture de conformité, contrôles dans l'arbre du lot ; l'agent qui
  conduit le chantier fusionne alors, repasse les contrôles sur `develop`, puis met
  `ETAT.md` à jour. Un seul agent fusionne, un lot à la fois. `main` n'avance qu'à la
  fin du chantier, avant la porte : l'agent y fusionne `develop` et pousse `main` ; la
  CI tourne une fois, il regarde son résultat, corrige si elle échoue, et l'écrit dans
  le rapport. Personne ne la surveille entre deux portes.
- **Les mesures ne se parallélisent pas** : deux bancs simultanés sur la même machine se
  faussent l'un l'autre.
- **Jamais plus de huit sous-agents en même temps** (DEC-238, qui remplace les cinq de
  DEC-106) : l'agent qui conduit le chantier compte ceux qui tournent avant d'en lancer ou
  d'en réveiller un ; au-delà de huit, le suivant attend. Un sous-agent qui en lance lui-même compte pour autant.
  Une neuvième place existe pour les seuls specs et designs de P2 pendant la fin de P1 (DEC-240) : un agent
  à la fois, qui ne compile rien, jamais pour P1. Deux places de plus existent pour le code des seules
  crates-frontière de `gpu.md` (DEC-242) : un auteur, ou une relecture ; jamais pour P1.
- **`docs/specs/A-FAIRE-DANS-L-ORDRE.md` est modifié par un seul agent à la fois**, à la fin de son étape,
  et jamais dans un arbre de lot : l'implémenteur rend sa mise à jour dans son message.
- Un agent qui a besoin d'un changement dans le lot d'un autre le demande ; il ne le fait
  pas.

## Ce qu'un agent ne fait jamais

- Écrire du code dans une crate dont le design n'est pas `VALIDÉ`.
- Remplir un bloc « Validation » ou écrire `Statut : VALIDÉ`.
- Enchaîner sur le chantier suivant.
- Copier, traduire ou paraphraser du code de l'app de référence ; faire entrer un nom de fichier ou de
  symbole de l'app de référence dans le dépôt.
- Faire pareil que l'app de référence : reprendre sa structure, son découpage, ses noms.
- Nommer ou citer de l'app de référence dans le moteur : code, fichiers, commandes, messages.
- Écrire une valeur en dur : toute valeur de comportement est un réglage.
- Écrire `unsafe` hors d'une crate-frontière autorisée, contourner le compilateur, ou
  écrire dans `tools/frontieres-autorisees.txt` : seul l'agent qui conduit le chantier le
  fait, dossier fait (DEC-086).
- Écrire ou demander un `unsafe` sans avoir cherché sur le web une solution qui s'en
  passe, ou sans justification écrite (DEC-083).
- Modifier Trillion3D, laisser une limite du web brider le moteur natif, ou reprendre un
  nom de Trillion3D parce qu'il existe là-bas : le moteur a ses noms (DEC-060).
- Ajouter une dépendance sans l'avoir inscrite dans un design, ou une dépendance dont la
  licence n'est pas dans la liste blanche de `deny.toml` (DEC-061).
- Ajouter une action sans la commande correspondante.
- Publier un chiffre sans banc, sans commande et sans commit.
- Rendre une livraison de code sans sa relecture complète, ou faire lui-même la relecture
  complète du code qu'il a écrit (DEC-078).
- Committer ailleurs que sur la branche de son lot. Seul l'agent qui conduit le chantier
  committe sur `develop` et y fusionne un lot (DEC-079, DEC-089).
- Fusionner un lot qui n'a pas passé sa relecture complète, la conformité et les
  contrôles.
- Pousser autre chose que `develop` après un lot relu et fusionné — et seul l'agent qui
  conduit le chantier le fait (DEC-085, DEC-089) —, ou `main` ailleurs qu'à la fin d'un
  chantier ; pousser une branche de lot, pousser en force, ou réécrire l'historique.
- Lancer de l'app de référence pendant qu'un banc tourne, ou rapporter dans le dépôt un nom, une capture
  ou un fichier de l'app de référence. Seule exception : les images de nos scènes de comparaison
  rendues par l'app de référence, publiées par les bancs `cmp-*` et les rapports.

## Rendre la main

Tout agent termine par un message court :

- ce qui est fait, fichier par fichier ;
- ce qui ne l'est pas, et pourquoi ;
- les contrôles lancés et leur résultat (`tools/check.sh`, étape par étape) ;
- les écarts, doutes et questions pour le mainteneur ;
- pour une livraison de code, le compte rendu de sa relecture complète (DEC-078), rendu
  par l'agent qui l'a lancée ;
- la mise à jour de `docs/specs/A-FAIRE-DANS-L-ORDRE.md` : faite, pour l'agent qui en a la charge à la fin
  de son étape ; proposée dans le message, pour un implémenteur, qui ne modifie jamais ce
  fichier dans son arbre de lot.

Quand le mainteneur dit qu'il s'absente, l'agent ne pose pas de question et ne s'arrête
pas pour un doute (DEC-090). Il cherche la réponse dans les specs (`docs/specs/`,
`docs/references/`) ; si elles se taisent, il regarde comment font les autres
applications 3D, moteurs et outils de création, sans rien copier ni reprendre leurs noms.
Il choisit, puis consigne son choix dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md` (« Choix faits en l'absence
du mainteneur ») et dans le rapport du chantier. Les portes STOP restent au mainteneur.
Quand il est là, une question se pose toujours par un questionnaire (DEC-088).

## Consignes de lancement

Textes à donner tels quels à un agent. Remplacer ce qui est entre chevrons.

### Étudier l'état de l'art d'un sujet

> Tu es l'agent de recherche et développement de Trillion3D Desktop. Lis `AGENTS.md` et
> `.claude/agents/recherche.md`. Écris `docs/references/etude-<sujet>.md` : l'état de l'art du
> sujet sur internet, ce qui fera de nous les meilleurs, ce que les designs écrits doivent
> prévoir, où le reste se range dans le plan, les bancs de préparation à écrire, et ce qui
> n'est pas vérifié. N'écris rien d'autre, ne lance ni cargo ni banc.

### Relire ou compléter une spec

> Tu es lecteur-spec sur le projet Trillion3D Desktop. Lis `AGENTS.md`, puis
> `.claude/agents/lecteur-spec.md`. Reprends la spec `docs/specs/<systeme>.md` et sa trace
> locale `.ue-ref/lecture/<systeme>.md`. Lève les points suivants : <liste des
> `[à vérifier]` ou des questions de l'architecte>. Amende la spec, mets à jour sa
> section 15 et la trace. N'écris rien d'autre.

### Rédiger un design

> Tu es architecte sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/specs/A-FAIRE-DANS-L-ORDRE.md`,
> `docs/specs/P#-…/000-presentation-du-chantier/001-chantier-….md` et `.claude/agents/architecte.md`. Rédige
> `docs/design/<systeme>.md` selon `docs/regles/gabarits/design.md`, à partir des specs
> <liste>. Arrête-toi au statut `BROUILLON` et rends la main : tu n'écris pas de code et
> tu ne valides rien.

### Relire un design ou une spec

> Tu es agent de conformité sur le projet Trillion3D Desktop. Lis `AGENTS.md` et
> `.claude/agents/conformite.md`. Relis `<fichier>`. Rends la liste des écarts aux règles,
> du plus grave au moins grave, avec la ligne concernée. Ne corrige rien toi-même.

### Implémenter un lot

> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/specs/A-FAIRE-DANS-L-ORDRE.md` et
> `.claude/agents/implementeur.md`. Le design `docs/design/<systeme>.md` est `VALIDÉ`.
> Tu travailles dans ton arbre de travail git, sur la branche `lot/<P#>-<systeme>-<L#>`,
> et tu y committes ; ni sur `develop` ni sur `main`, aucun push.
> Implémente le lot <L#> : uniquement les fichiers que ce lot possède. Tu peux lire le
> source de l'app de référence pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre
> dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

### Implémenter une tâche de P0

> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/specs/A-FAIRE-DANS-L-ORDRE.md`,
> `docs/specs/P0-squelette-du-projet/000-presentation-du-chantier/001-chantier-squelette.md` et `.claude/agents/implementeur.md`. P0 est dispensé de la porte
> « design validé » (DEC-013) : ton guide est le brief. Tu travailles dans ton arbre de
> travail git, sur la branche que nomme la table « Ordre et fichiers » du brief (`lot/P0-<nom>`), et tu y committes ; ni sur `develop` ni sur `main`,
> aucun push. Réalise la tâche <n> : uniquement dans `t3dd_profiling`, dans l'outillage
> hors de `crates/`, ou dans la configuration du workspace, selon la tâche. Consigne tes
> choix et tes chiffres pour `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`.

### Reprendre les corrections d'une relecture complète

> La relecture complète de ton lot (DEC-078) a modifié des fichiers dans ton arbre de
> travail, sans rien committer : <liste des corrections, `fichier:ligne` et raison>.
> Relis chaque correction. Si l'une casse le design ou le brief, ne la garde pas et dis
> pourquoi. Repasse `tools/check.sh`, puis committe sur la branche de
> ton lot ; ni sur `develop` ni sur `main`, aucun push.

### Mesurer et rapporter

> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`,
> `docs/specs/P#-…/000-presentation-du-chantier/001-chantier-….md` et `.claude/agents/mesures.md`. Lance les bancs du
> chantier <P#> sur la machine de mesure, un à la fois, et rédige
> `rapport.md` dans le dossier du chantier (`docs/specs/P#-…/000-presentation-du-chantier/`) selon le gabarit. Un critère non mesuré s'écrit « non
> mesuré ».
