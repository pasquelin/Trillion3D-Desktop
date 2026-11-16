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

### Rappels

- Avant toute chose : lire `docs/plan/ETAT.md`.
- Les portes STOP s'appliquent à toi : tu t'arrêtes et tu rends la main.
- Le source Unreal se lit, il ne se modifie pas ; son chemin est dans `.ue-ref/chemins.md`.
- Trillion3D se lit, il ne se modifie pas ; son chemin est dans le même fichier.
- Un seul banc à la fois sur la machine.
- Aucun commit, aucun push sans demande explicite du mainteneur. Le dépôt est privé.
  Une seule exception (DEC-062) : un implémenteur committe sur la branche de son lot, dans
  son arbre de travail. Jamais sur `main`, jamais de push, jamais de fusion sans demande.
- Les implémenteurs se lancent avec l'isolation par arbre de travail git (`worktree`) :
  un lot, un arbre, une branche.
- Le source Unreal se lit ; l'application Unreal peut aussi être lancée sur la machine
  quand la lecture ne suffit pas à comprendre (DEC-068). Jamais pendant un banc.
- Aucun `unsafe` hors d'une crate-frontière autorisée ; tu n'écris jamais dans
  `tools/frontieres-autorisees.txt`.
