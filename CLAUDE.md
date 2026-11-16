# Trillion3D Desktop

@AGENTS.md

## Propre à Claude Code

Les règles sont dans `AGENTS.md` (ci-dessus) et dans `docs/`. Cette section ne dit que ce
qui concerne l'outil.

### Sous-agents

Définis dans `.claude/agents/`. Chacun renvoie à son brief dans `docs/agents/`.

| Sous-agent | Rôle | Modèle |
|------------|------|--------|
| `lecteur-spec` | lit Unreal et écrit une spec ; lit Trillion3D et écrit une étude | Sonnet |
| `architecte` | écrit un design | le plus capable (`fable`) |
| `implementeur` | code un lot d'un design validé | le plus capable (`fable`) |
| `conformite` | relit specs, designs et code | le plus capable (`fable`) |
| `mesures` | bancs et rapport de chantier | Sonnet |

Modèles fixés par le mainteneur (DEC-006, DEC-046). `fable` est l'alias du modèle le plus
capable à ce jour : le changer dans `.claude/agents/` quand un modèle plus capable existe.

### Commandes

Définies dans `.claude/commands/`.

| Commande | Effet |
|----------|-------|
| `/etat` | résume l'état du projet et la prochaine action possible |
| `/chantier P#` | déroule l'étape suivante du chantier (P0 à P10, P3b, P3c, P6b, P8b), jusqu'à la prochaine porte |
| `/spec <systeme>` | relit ou complète une spec |
| `/design <systeme>` | rédige un design |
| `/implementer <design> <lot>` | implémente un lot d'un design validé |
| `/mesurer P#` | lance les bancs et rédige le rapport |
| `/conformite [fichier]` | contrôle de conformité |

`/full-review`, la relecture complète d'une livraison (DEC-078), n'est pas dans ce dépôt :
c'est un skill du poste du mainteneur (`~/.claude/skills/full-review/`). S'il manque sur
la machine, dis-le et arrête-toi : une relecture « à la main » ne le remplace pas.

### Rappels

- Avant toute chose : lire `docs/plan/ETAT.md`.
- Les portes STOP s'appliquent à toi : tu t'arrêtes et tu rends la main.
- Le source Unreal se lit, il ne se modifie pas ; son chemin est dans `.ue-ref/chemins.md`.
- Trillion3D se lit, il ne se modifie pas ; son chemin est dans le même fichier.
- Un seul banc à la fois sur la machine.
- Tu conduis le chantier en autonomie (DEC-079) : tu committes sur `main` ce qui s'y écrit
  (règles, plan, état, designs, rapports), tu fusionnes un lot dans `main` dès qu'il a
  passé sa relecture complète, la conformité et les contrôles, puis tu lances le lot
  suivant. Tu ne rends pas la main pour demander un commit ou une fusion.
- Un implémenteur ne committe que sur la branche de son lot, dans son arbre de travail
  (DEC-062) : jamais sur `main`, jamais de fusion.
- Aucun push vers un remote sans demande explicite du mainteneur. Le dépôt est privé.
- Les implémenteurs se lancent avec l'isolation par arbre de travail git (`worktree`) :
  un lot, un arbre, une branche.
- Chaque livraison de code passe par `/full-review` avant d'être rendue au mainteneur
  (DEC-078). C'est toi qui le lances, pas le sous-agent qui a écrit le code : dans l'arbre
  du lot, avec `--base` au commit de `main` d'où le lot est parti. Ses corrections
  reviennent à l'implémenteur, qui les vérifie et les committe sur sa branche. Le
  sous-agent `conformite` relit ensuite le code final. Les performances y sont
  prioritaires (DEC-080) : un défaut de performance relevé se corrige, il ne se note pas.
- Le source Unreal se lit ; l'application Unreal peut aussi être lancée sur la machine
  quand la lecture ne suffit pas à comprendre (DEC-068). Jamais pendant un banc.
- Aucun `unsafe` hors d'une crate-frontière autorisée ; tu n'écris jamais dans
  `tools/frontieres-autorisees.txt`.
- `unsafe` n'est admis que si l'on ne peut pas faire autrement, et justifié (DEC-083).
  Avant d'en écrire, d'en demander ou d'en proposer un, tu cherches sur le web une
  solution qui s'en passe, et tu écris ce que tu as cherché, tes sources et pourquoi
  rien ne convient.
