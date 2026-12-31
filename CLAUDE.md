# Trillion3D Desktop

@AGENTS.md

## Propre à Claude Code

Les règles sont dans `AGENTS.md` (ci-dessus) et dans `docs/`. Cette section dit seulement ce qui concerne l'outil.

### Sous-agents et modèles (DEC-084)

Définis dans `.claude/agents/`. Nomme le modèle à chaque lancement. Cette table est la seule du dépôt. Lancement : `docs/regles/12-lancer-les-agents.md`.

| Modèle | Pour quoi | Sous-agents |
|--------|-----------|-------------|
| `opus` | le code et ses relectures | `architecte` pour une spec ou un design (tu le relis et le contestes avant la porte), `implementeur`, `conformite`, `mesures` quand il écrit un banc |
| `sonnet` | recherche, travail mécanique (un rebase, une correction déjà décrite), tout texte qu'une personne lit | `recherche`, `mesures` quand il lance des bancs existants et rédige le rapport |
| `haiku` | une petite tâche qui ne juge rien : liste, compte, tri | aucun |

- Jamais `fable` pour un sous-agent (DEC-322). Jamais de fork non plus : un relecteur est un agent neuf, à qui tu dis de relire seulement.
- `CLAUDE_CODE_SUBAGENT_MODEL=opus` dans `.claude/settings.json` rattrape un lancement sans modèle nommé.
- Dans OpenCode, un sous-agent est une session neuve : `opus` est Opus 5.5, `sonnet` Sonnet 5.5, `haiku` Haiku 5.5 (DEC-120).

### Commandes

Définies dans `.claude/commands/`.

| Commande | Effet |
|----------|-------|
| `/etat` | résume l'état du projet et la prochaine action possible |
| `/chantier P#` | déroule l'étape suivante du chantier (P1 à P11), jusqu'à la prochaine porte |
| `/spec <systeme>` | relit ou complète une spec |
| `/design <systeme>` | rédige un design |
| `/implementer <design> <lot>` | implémente un lot d'un design validé |
| `/mesurer P#` | lance les bancs et rédige le rapport |
| `/conformite [fichier]` | contrôle de conformité |
| `/recherche <sujet>` | étude de recherche et développement sur internet |

`/quality-review` (DEC-078) est un skill du poste du mainteneur (`~/.claude/skills/quality-review/`), pas de ce dépôt. S'il manque, dis-le et arrête-toi : une relecture « à la main » ne le remplace pas.

### Tu conduis (session principale)

Lis `docs/regles/19-conduire-le-travail.md` avant toute chose, et de nouveau après un résumé du contexte. Un sous-agent ne le lit pas.

## Compact Instructions

Quand tu résumes cette conversation, garde mot pour mot :

- la spec et le lot en cours, leur branche et leur arbre ;
- chaque agent lancé : rôle, modèle, tâche, état ;
- chaque choix du mainteneur fait dans la session, avec ses mots ;
- les contrôles lancés et leur résultat ; ce qui reste à faire, dans l'ordre ;
- les chemins des fichiers de règles et de specs lus, pour les relire.
