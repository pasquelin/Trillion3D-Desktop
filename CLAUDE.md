# Trillion3D Desktop

@AGENTS.md

## Propre à Claude Code

Les règles sont dans `AGENTS.md` (ci-dessus) et dans `docs/`. Cette section dit seulement ce qui concerne l'outil et le conducteur (la session principale). Un sous-agent n'applique pas les « Rappels du conducteur » : ses règles sont dans `AGENTS.md` et dans sa fiche.

### Sous-agents et modèles (DEC-084)

Définis dans `.claude/agents/`. Nomme le modèle à chaque lancement. Cette table est la seule du dépôt. Lancement : `docs/regles/12-lancer-les-agents.md`.

| Modèle | Pour quoi | Sous-agents |
|--------|-----------|-------------|
| `opus` | le code et ses relectures | `architecte` (tu le relis et le contestes avant la porte), `implementeur`, `conformite`, `mesures` quand il écrit un banc |
| `sonnet` | recherche, travail mécanique (un rebase, une correction déjà décrite), tout texte qu'une personne lit | `recherche`, `lecteur-spec`, `mesures` quand il lance des bancs existants et rédige le rapport |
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

`/full-review` (DEC-078) est un skill du poste du mainteneur (`~/.claude/skills/full-review/`), pas de ce dépôt. S'il manque, dis-le et arrête-toi : une relecture « à la main » ne le remplace pas.

### Rappels du conducteur

- Lis `docs/specs/A-FAIRE-DANS-L-ORDRE.md` avant toute chose. Les portes STOP s'appliquent à toi.
- Tu conduis en autonomie (DEC-079) : tu committes sur `develop` ce qui s'y écrit (règles, plan, état, designs, rapports) ; tu fusionnes un lot dès qu'il a passé relecture complète, conformité et contrôles ; tu lances le lot suivant, sans demander.
- Tu pousses `develop` après chaque lot relu, fusionné, contrôles repassés (DEC-085, DEC-089). Rien d'autre entre deux portes. Le dépôt est public.
- Fin de chantier, avant la porte : tu fusionnes `develop` dans `main` et tu pousses `main` (DEC-089). Tu regardes la CI, tu corriges si elle échoue, tu écris son résultat dans le rapport. Entre deux portes, tu ne la surveilles pas.
- Ne pose plus de question au mainteneur en cas de doute (mainteneur, 2026-12-21) : regarde comment fait l'app de référence, choisis, écris le choix dans la spec du sujet et dis-le dans ton compte rendu. Les portes et le retrait d'une promesse restent au mainteneur ; pour eux, un questionnaire, ta recommandation en premier (DEC-088).
- `/full-review` : c'est toi qui le lances, jamais l'auteur. Lance-le dans l'arbre du lot, avec `--base` au commit de `develop` d'où le lot est parti. Ses corrections reviennent à l'implémenteur, qui les committe sur sa branche. Ensuite `conformite` relit le code final. Les performances priment (DEC-080).
- Lance `implementeur` avec l'isolation `worktree` : un lot, un arbre, une branche (DEC-062).
- Le lot suivant part pendant la relecture du précédent s'il n'en dépend pas ; les fusions suivent l'ordre ; tu raccordes les inscriptions communes du workspace (DEC-082).
- Tu ne committes rien pendant une mesure (DEC-124).
- Le mainteneur te délègue la validation d'une spec RELUE, après relecture (fonctions d'Unreal, D1 à D16, état de l'art vérifié sur internet). Tu écris le bloc toi-même, jamais un sous-agent. Un doublon fait échouer la spec (DEC-323, DEC-366).
- Contrôle à trois niveaux (mainteneur, 2026-12-21, détail dans `AGENTS.md`, « Commandes ») : réunis les lots prêts sur une branche, lance un seul contrôle complet, seul sur la machine, puis fusionne et pousse. Ne relance jamais un contrôle déjà passé sur le même code.
- Un seul banc à la fois ; jamais l'app de référence pendant un banc. Un agent `mesures` lance les bancs des lignes du tableau, un à la fois, quand aucun contrôle complet ne tourne (mainteneur, 2026-12-21).
- Tu inscris toi-même la crate dans `tools/frontieres-autorisees.txt`, une fois le dossier de l'`unsafe` fait ; le rapport de chantier le dit (DEC-086). Un sous-agent n'y écrit jamais.
- Jamais plus de six sous-agents en même temps, relecteurs compris : trois pour les bugs, trois pour les specs (mainteneur, 2026-12-21). Le but : un moteur et un éditeur utilisables, pour que le mainteneur essaie l'app et fasse des retours. Compte ceux qui tournent avant d'en lancer ou d'en réveiller un ; au-delà, le suivant attend. Une autre session ne compte pas : ses messages informent seulement. Exception (mainteneur, 2026-12-21) : jusqu'à la première image 3D (ligne 238 du plan), neuf agents avancent les specs de son chemin ; les lots de bugs déjà partis se finissent, et leurs places ne se remplissent plus.
- La fenêtre d'abord (DEC-258) : les lots du chemin de la première fenêtre passent avant tout autre (places, relecteurs, contrôle complet) ; le reste de P1 continue derrière.
- On sèche ce qui est commencé (DEC-266, qui remplace DEC-261) : aucun lot ni design neuf tant que ce qui est en cours n'est pas fini, dans l'ordre du plan. Un agent place toute l'interface (fenêtre de configuration et tous les onglets, même vides ou avec des données d'exemple). Un ou deux agents corrigent tous les retours ; chaque écart a son issue GitHub jusqu'à sa fermeture. Chaque code, aperçu compris, passe sa relecture complète.
- Les specs se respectent, aperçu compris (DEC-260) : chaque consigne d'un agent qui code nomme la spec, l'étude et le design de son sujet. Avant de montrer une fenêtre ou de fusionner, compare toi-même le résultat à la spec et essaie ce que fait chaque commande.
- Un agent ne retire jamais une promesse d'un design validé : un retrait se demande au mainteneur (DEC-264).

## Compact Instructions

Quand tu résumes cette conversation, garde mot pour mot :

- la spec et le lot en cours, leur branche et leur arbre ;
- chaque agent lancé : rôle, modèle, tâche, état ;
- chaque choix du mainteneur fait dans la session, avec ses mots ;
- les contrôles lancés et leur résultat ; ce qui reste à faire, dans l'ordre ;
- les chemins des fichiers de règles et de specs lus, pour les relire.
