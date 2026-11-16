# Travailler avec des agents

> Source de vérité pour tout agent, quel que soit l'outil qui le lance.
> La configuration Claude Code (`.claude/`) ne fait qu'y renvoyer.

## Les cinq rôles

| Rôle | Fait | Ne fait jamais | Brief |
|------|------|----------------|-------|
| **lecteur-spec** | Lit le source Unreal, écrit ou amende une spec ; lit Trillion3D, écrit ou complète une étude | design, code Rust | `lecteur-spec.md` |
| **architecte** | Écrit un design à partir des specs | code Rust, validation | `architecte.md` |
| **implémenteur** | Code un lot d'un design validé, avec ses tests | dévier du design, faire comme Unreal | `implementeur.md` |
| **mesures** | Écrit et lance les bancs, rédige le rapport | embellir un chiffre | `mesures.md` |
| **conformité** | Relit specs, designs et code face aux règles | corriger à la place de l'auteur sans le dire | `conformite.md` |

Tout agent peut lire le source d'Unreal, quel que soit son rôle : c'est une base d'étude
pour comprendre comment mieux faire (DEC-017). Lire donne des obligations : on lit puis
on referme, on ne fait jamais pareil, on n'emprunte aucun nom, et on reporte dans la spec
ce qu'on a appris (`docs/regles/01-lire-specifier-concevoir.md`, §4).

Modèles : lecteurs-spec et mesures sur Sonnet (DEC-006, DEC-046) ; architecte,
implémenteur et conformité sur le modèle le plus capable (DEC-046).

## Ce que tout agent lit avant d'agir

1. `AGENTS.md` — les règles en une page.
2. `docs/plan/ETAT.md` — où en est le projet, quelles portes sont ouvertes.
3. Le brief de son chantier : `docs/plan/P#-….md`.
4. Le brief de son rôle : `docs/agents/<role>.md`.

## Le déroulé d'un chantier

```
 specs relues ──► designs ──► conformité ──► STOP ──► lots de code ──► mesures ──► rapport ──► STOP
 lecteur-spec     architecte   conformité   mainteneur  implémenteurs    mesures     mesures   mainteneur
                                             valide       en parallèle
```

| Étape | Qui | Entrée | Sortie | Parallèle ? |
|-------|-----|--------|--------|:---:|
| 1. Relire les specs du chantier, compléter les lectures listées dans `ETAT.md`, lever les `[à vérifier]` décisifs | lecteur-spec | specs, trace locale | specs amendées | oui, une spec par agent |
| 2. Rédiger les designs | architecte | specs, règles, brief du chantier | `docs/design/*.md`, statut `BROUILLON` | oui, un design par agent |
| 3. Relire | conformité | designs | remarques, puis statut `SOUMIS` | oui |
| 4. **STOP-design** | mainteneur | designs soumis | bloc « Validation » rempli | — |
| 5. Implémenter | implémenteur | design `VALIDÉ`, un lot | code, tests, exemple, committés sur la branche du lot | oui, un lot par agent, chacun dans son arbre de travail |
| 6. Relire le code | conformité | branche du lot | remarques | oui |
| 6 bis. Fusionner | **à la demande du mainteneur** | lots relus | `main` à jour | un lot à la fois |
| 7. Mesurer | mesures | code fusionné | bancs, résultats JSON | non : une mesure à la fois sur la machine |
| 8. Rapport | mesures | résultats | `docs/rapports/RAPPORT-P#.md` | — |
| 9. **STOP-chantier** | mainteneur | rapport | accord pour le chantier suivant | — |

## Règles de parallélisme

- **Un fichier, un propriétaire.** Deux agents ne modifient jamais le même fichier en même
  temps. Le design fixe les fichiers de chaque lot (section « Découpage en lots »).
- **Un lot, un arbre de travail git, une branche** (DEC-062). L'implémenteur committe sur
  la branche de son lot ; il ne touche ni à `main`, ni au dossier principal du dépôt. Avec
  Claude Code, le sous-agent `implementeur` se lance avec l'isolation par arbre de
  travail. Sans cela, les contrôles du workspace d'un agent échouent sur le code en cours
  d'un autre.
- **Un arbre part du dernier commit de `main`.** Le design validé, et tout ce dont un lot
  dépend, doit y être committé avant le lancement des lots : c'est une demande à faire au
  mainteneur. De même, un lot qui dépend d'un autre attend sa fusion.
- **Chaque arbre a son dossier de build** : le premier build d'un lot est un build à
  froid. P0 mesure ce coût et dit s'il faut un cache partagé.
- **La fusion vers `main` attend le mainteneur** : relecture de conformité, contrôles
  repassés sur `main` après fusion, puis mise à jour de `ETAT.md` par un seul agent.
- **Les mesures ne se parallélisent pas** : deux bancs simultanés sur la même machine se
  faussent l'un l'autre.
- **`docs/plan/ETAT.md` est modifié par un seul agent à la fois**, à la fin de son étape,
  et jamais dans un arbre de lot : l'implémenteur rend sa mise à jour dans son message.
- Un agent qui a besoin d'un changement dans le lot d'un autre le demande ; il ne le fait
  pas.

## Ce qu'un agent ne fait jamais

- Écrire du code dans une crate dont le design n'est pas `VALIDÉ`.
- Remplir un bloc « Validation » ou écrire `Statut : VALIDÉ`.
- Enchaîner sur le chantier suivant.
- Copier, traduire ou paraphraser du code Unreal ; faire entrer un nom de fichier ou de
  symbole Unreal dans le dépôt.
- Faire pareil qu'Unreal : reprendre sa structure, son découpage, ses noms.
- Nommer ou citer Unreal dans le moteur : code, fichiers, commandes, messages.
- Écrire une valeur en dur : toute valeur de comportement est un réglage.
- Écrire `unsafe` hors d'une crate-frontière autorisée, contourner le compilateur, ou
  écrire dans `tools/frontieres-autorisees.txt`.
- Modifier Trillion3D, laisser une limite du web brider le moteur natif, ou reprendre un
  nom de Trillion3D parce qu'il existe là-bas : le moteur a ses noms (DEC-060).
- Ajouter une dépendance sans l'avoir inscrite dans un design, ou une dépendance dont la
  licence n'est pas dans la liste blanche de `deny.toml` (DEC-061).
- Ajouter une action sans la commande correspondante.
- Publier un chiffre sans banc, sans commande et sans commit.
- Committer ailleurs que sur la branche de son lot ; committer sur `main` ou fusionner
  sans demande explicite du mainteneur.
- Pousser vers un remote, ou réécrire l'historique, sans demande explicite du mainteneur.
- Lancer Unreal pendant qu'un banc tourne, ou rapporter dans le dépôt un nom, une capture
  ou un fichier d'Unreal. Seule exception : les images de nos scènes de comparaison
  rendues par Unreal, publiées par les bancs `cmp-*` et les rapports.

## Rendre la main

Tout agent termine par un message court :

- ce qui est fait, fichier par fichier ;
- ce qui ne l'est pas, et pourquoi ;
- les contrôles lancés et leur résultat (`tools/check-conformite.sh`, `cargo check`,
  tests) ;
- les écarts, doutes et questions pour le mainteneur ;
- la mise à jour de `docs/plan/ETAT.md` : faite, pour l'agent qui en a la charge à la fin
  de son étape ; proposée dans le message, pour un implémenteur, qui ne modifie jamais ce
  fichier dans son arbre de lot.

## Consignes de lancement

Textes à donner tels quels à un agent. Remplacer ce qui est entre chevrons.

### Relire ou compléter une spec

> Tu es lecteur-spec sur le projet Trillion3D Desktop. Lis `AGENTS.md`, puis
> `docs/agents/lecteur-spec.md`. Reprends la spec `docs/specs/<systeme>.md` et sa trace
> locale `.ue-ref/lecture/<systeme>.md`. Lève les points suivants : <liste des
> `[à vérifier]` ou des questions de l'architecte>. Amende la spec, mets à jour sa
> section 15 et la trace. N'écris rien d'autre.

### Rédiger un design

> Tu es architecte sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`,
> `docs/plan/<brief du chantier>.md` et `docs/agents/architecte.md`. Rédige
> `docs/design/<systeme>.md` selon `docs/gabarits/design.md`, à partir des specs
> <liste>. Arrête-toi au statut `BROUILLON` et rends la main : tu n'écris pas de code et
> tu ne valides rien.

### Relire un design ou une spec

> Tu es agent de conformité sur le projet Trillion3D Desktop. Lis `AGENTS.md` et
> `docs/agents/conformite.md`. Relis `<fichier>`. Rends la liste des écarts aux règles,
> du plus grave au moins grave, avec la ligne concernée. Ne corrige rien toi-même.

### Implémenter un lot

> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md` et
> `docs/agents/implementeur.md`. Le design `docs/design/<systeme>.md` est `VALIDÉ`.
> Tu travailles dans ton arbre de travail git, sur la branche `lot/<P#>-<systeme>-<L#>`,
> et tu y committes ; jamais sur `main`, aucun push.
> Implémente le lot <L#> : uniquement les fichiers que ce lot possède. Tu peux lire le
> source Unreal pour comprendre, jamais pour faire pareil, et aucun de ses noms n'entre
> dans le code. Si le design est incomplet ou faux, arrête-toi et dis-le.

### Implémenter une tâche de P0

> Tu es implémenteur sur le projet Trillion3D Desktop. Lis `AGENTS.md`, `docs/plan/ETAT.md`,
> `docs/plan/P0-squelette.md` et `docs/agents/implementeur.md`. P0 est dispensé de la porte
> « design validé » (DEC-013) : ton guide est le brief. Tu travailles dans ton arbre de
> travail git, sur la branche que nomme la table « Ordre et fichiers » du brief (`lot/P0-<nom>`), et tu y committes ; jamais sur `main`,
> aucun push. Réalise la tâche <n> : uniquement dans `t3dd_profiling`, dans l'outillage
> hors de `crates/`, ou dans la configuration du workspace, selon la tâche. Consigne tes
> choix et tes chiffres pour `docs/design/workspace.md`.

### Mesurer et rapporter

> Tu es agent de mesures sur le projet Trillion3D Desktop. Lis `AGENTS.md`,
> `docs/plan/<brief du chantier>.md` et `docs/agents/mesures.md`. Lance les bancs du
> chantier <P#> sur la machine de référence, un à la fois, et rédige
> `docs/rapports/RAPPORT-<P#>.md` selon le gabarit. Un critère non mesuré s'écrit « non
> mesuré ».
