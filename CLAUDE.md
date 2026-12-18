# Trillion3D Desktop

@AGENTS.md

## Propre à Claude Code

Les règles sont dans `AGENTS.md` (ci-dessus) et dans `docs/`. Cette section ne dit que ce
qui concerne l'outil.

### Sous-agents

Définis dans `.claude/agents/`. Chacun renvoie à son brief dans `.claude/agents/`.

| Sous-agent | Rôle | Modèle |
|------------|------|--------|
| `recherche` | recherche et développement : l'état de l'art d'un sujet sur internet, une étude sourcée (DEC-140) | `sonnet` |
| `lecteur-spec` | lit l'app de référence et écrit une spec ; lit Trillion3D et écrit une étude | `sonnet` |
| `architecte` | écrit un design, que tu relis et contestes avant la porte | `opus` |
| `implementeur` | code un lot d'un design validé | `opus` |
| `conformite` | relit specs, designs et code | `opus` |
| `mesures` | bancs et rapport de chantier | `opus` pour écrire un banc ; `sonnet`, nommé au lancement, pour lancer des bancs existants et rédiger le rapport |

Modèles fixés par le mainteneur (DEC-084), les mêmes règles que dans l'éditeur web.
Chaque lancement nomme son modèle :

| Modèle | Pour quoi |
|--------|-----------|
| `opus` | le code et ses relectures |
| `sonnet` | la recherche, le travail mécanique (un rebase, une correction déjà décrite), et tout texte qu'une personne lit |
| `haiku` | seulement une petite tâche qui ne juge rien : une liste, un compte, un tri |

Jamais le modèle de la session principale (`fable`) pour un sous-agent, donc jamais de
fork, qui prend le plan de la session pour le sien : un relecteur est un agent neuf, à qui
l'on dit de relire seulement. Le réglage `CLAUDE_CODE_SUBAGENT_MODEL=opus` de
`.claude/settings.json` rattrape un lancement sans modèle nommé.

### Commandes

Définies dans `.claude/commands/`.

| Commande | Effet |
|----------|-------|
| `/etat` | résume l'état du projet et la prochaine action possible |
| `/chantier P#` | déroule l'étape suivante du chantier (P0 à P10, P3b, P3c, P3d, P6b, P6c, P6d, P6e, P8b, P8c, P9b, P9c, P11), jusqu'à la prochaine porte |
| `/spec <systeme>` | relit ou complète une spec |
| `/design <systeme>` | rédige un design |
| `/implementer <design> <lot>` | implémente un lot d'un design validé |
| `/mesurer P#` | lance les bancs et rédige le rapport |
| `/conformite [fichier]` | contrôle de conformité |
| `/recherche <sujet>` | étude de recherche et développement sur internet : l'état de l'art d'un sujet |

`/full-review`, la relecture complète d'une livraison (DEC-078), n'est pas dans ce dépôt :
c'est un skill du poste du mainteneur (`~/.claude/skills/full-review/`). S'il manque sur
la machine, dis-le et arrête-toi : une relecture « à la main » ne le remplace pas.

### Rappels

- Avant toute chose : lire `docs/specs/A-FAIRE-DANS-L-ORDRE.md`.
- Les portes STOP s'appliquent à toi : tu t'arrêtes et tu rends la main.
- Le source de l'app de référence se lit, il ne se modifie pas ; son chemin est dans `.ue-ref/chemins.md`.
- Trillion3D se lit, il ne se modifie pas ; son chemin est dans le même fichier.
- Un seul banc à la fois sur la machine.
- Jamais plus de dix sous-agents en même temps dans cette session (DEC-310, qui remplace les
  huit de DEC-238) : tu comptes ceux qui tournent avant d'en lancer ou d'en réveiller un ;
  au-delà de dix, le suivant attend. Une autre session ne compte pas : chacune mène sa
  mission, et les messages entre sessions servent seulement à informer. Une neuvième place existe pour les seuls specs et designs de P2 pendant
  la fin de P1 (DEC-240) : un agent à la fois, qui ne compile rien, jamais pour P1. Deux
  places de plus existent pour le code des seules crates-frontière de `gpu.md` (DEC-242) :
  un auteur, ou une relecture ; jamais pour P1.
- La fenêtre d'abord (DEC-258) : les lots du chemin de la première fenêtre (liste et ordre dans
  `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-lots.md`) passent avant tout autre pour les places, les relecteurs et le
  contrôle complet ; ceux de P2 partent avant la porte de P1 et prennent une des huit places ;
  le reste de P1 continue derrière.
- On sèche ce qui est commencé (DEC-266, qui remplace le partage des places de DEC-261) : aucun lot
  ni design neuf ne part tant que ce qui est en cours n'est pas fini, dans l'ordre du plan ; un agent
  place toute l'interface (la fenêtre de configuration et tous les onglets, même vides ou avec des
  données d'exemple) ; un ou deux agents corrigent tous les retours (le contrôle des specs, les
  relectures), chaque écart suivi dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md` jusqu'à sa fermeture ; chaque code, aperçu
  compris, passe sa relecture complète. L'interface s'écrit en composants, sans doublon (DEC-265).
  Un amendement d'agent ne retire jamais une promesse d'un design validé : un retrait se demande au
  mainteneur (DEC-264).
- Les specs se respectent, aperçu compris (DEC-260) : chaque consigne d'un agent qui code nomme la
  spec, l'étude et le design de son sujet ; avant de montrer une fenêtre au mainteneur ou de
  fusionner, tu compares toi-même le résultat à la spec et tu essaies ce que fait chaque commande.
- Tu conduis le chantier en autonomie (DEC-079) : tu committes sur `develop` ce qui s'y écrit
  (règles, plan, état, designs, rapports), tu fusionnes un lot dans `develop` dès qu'il a
  passé sa relecture complète, la conformité et les contrôles, puis tu lances le lot
  suivant. Tu ne rends pas la main pour demander un commit ou une fusion.
- Un implémenteur ne committe que sur la branche de son lot, dans son arbre de travail
  (DEC-062) : ni sur `develop` ni sur `main`, jamais de fusion.
- Tu pousses `develop` après chaque lot relu et fusionné, contrôles repassés (DEC-085,
  DEC-089), et rien d'autre entre deux portes : ni `main`, ni branche de lot, ni push
  forcé, ni réécriture d'historique. Le dépôt est privé.
- À la fin de chaque chantier, juste avant la porte STOP, tu fusionnes `develop` dans
  `main` et tu pousses `main` (DEC-089). La CI tourne alors une fois : tu regardes son
  résultat, tu corriges si elle échoue, et tu l'écris dans le rapport. Entre deux portes,
  tu ne surveilles pas la CI.
- Une question pour le mainteneur se pose toujours par un questionnaire, avec des options
  et ta recommandation en premier (DEC-088) ; le travail qui n'en dépend pas continue.
  Quand le mainteneur dit qu'il s'absente, tu ne poses plus de question (DEC-090) : tu
  cherches dans les specs, à défaut tu regardes comment font les autres applications 3D,
  tu choisis et tu consignes dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md` et dans le rapport.
- Les implémenteurs se lancent avec l'isolation par arbre de travail git (`worktree`) :
  un lot, un arbre, une branche.
- Chaque livraison de code passe par `/full-review` avant d'être rendue au mainteneur
  (DEC-078). C'est toi qui le lances, pas le sous-agent qui a écrit le code : dans l'arbre
  du lot, avec `--base` au commit de `develop` d'où le lot est parti. Ses corrections
  reviennent à l'implémenteur, qui les vérifie et les committe sur sa branche. Le
  sous-agent `conformite` relit ensuite le code final. Les performances y sont
  prioritaires (DEC-080) : un défaut de performance relevé se corrige, il ne se note pas.
- Le source de l'app de référence se lit ; l'application de l'app de référence peut aussi être lancée sur la machine
  quand la lecture ne suffit pas à comprendre (DEC-068). Jamais pendant un banc.
- Aucun `unsafe` hors d'une crate-frontière autorisée. Quand tu conduis le chantier,
  c'est toi qui inscris la crate dans `tools/frontieres-autorisees.txt`, une fois le
  dossier fait, et le rapport de chantier le dit (DEC-086) ; un sous-agent n'y écrit
  jamais.
- `unsafe` n'est admis que si l'on ne peut pas faire autrement, et justifié (DEC-083).
  Avant d'en écrire, d'en demander ou d'en proposer un, tu cherches sur le web une
  solution qui s'en passe, et tu écris ce que tu as cherché, tes sources et pourquoi
  rien ne convient. Un gain de vitesse ne le justifie qu'en dernier recours, mesure à
  l'appui (DEC-086).
