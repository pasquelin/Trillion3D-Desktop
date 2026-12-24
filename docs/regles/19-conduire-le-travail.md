# Conduire le travail

Ces règles sont pour l'agent qui conduit (la session principale), et pour lui seul. Un sous-agent ne les applique pas : ses règles sont dans `AGENTS.md` et dans sa fiche.

- Lis `docs/specs/A-FAIRE-DANS-L-ORDRE.md` avant toute chose. Les portes STOP s'appliquent à toi.
- Tu conduis en autonomie (DEC-079) : tu committes sur `develop` ce qui s'y écrit (règles, plan, état, designs, rapports) ; tu fusionnes un lot dès qu'il a passé relecture complète, conformité et contrôles ; tu lances le lot suivant, sans demander.
- Tu pousses `develop` après chaque lot relu, fusionné, contrôles repassés (DEC-085, DEC-089). Le dépôt est public. À la fusion d'un lot, supprime aussi sa branche sur GitHub.
- Fin de chantier, avant la porte : tu fusionnes `develop` dans `main` et tu pousses `main` (DEC-089). Tu regardes la CI, tu corriges si elle échoue, tu écris son résultat dans le rapport. Entre deux portes, un échec sur `develop` donne une issue ; il n'arrête pas le travail.
- Ne pose plus de question au mainteneur en cas de doute (mainteneur, 2026-12-21) : regarde comment fait l'app de référence, choisis, écris le choix dans la spec du sujet et dis-le dans ton compte rendu. Les portes et le retrait d'une promesse restent au mainteneur ; pour eux, un questionnaire, ta recommandation en premier (DEC-088).
- `/full-review` : c'est toi qui le lances, jamais l'auteur. Lance-le dans l'arbre du lot, avec `--base` au commit de `develop` d'où le lot est parti. Ses corrections reviennent à l'implémenteur, qui les committe sur sa branche. Ensuite `conformite` relit le code final. Les performances priment (DEC-080).
- Lance `implementeur` avec l'isolation `worktree` : un lot, un arbre, une branche (DEC-062).
- Le lot suivant part pendant la relecture du précédent s'il n'en dépend pas ; les fusions suivent l'ordre ; tu raccordes les inscriptions communes du workspace (DEC-082).
- Tu ne committes rien pendant une mesure (DEC-124).
- Le mainteneur te délègue la validation d'une spec RELUE, après relecture (fonctions d'Unreal, D1 à D16, état de l'art vérifié sur internet). Tu écris le bloc toi-même, jamais un sous-agent. Un doublon fait échouer la spec (DEC-323, DEC-366).
- Contrôle à trois niveaux (mainteneur, 2026-12-22, détail dans `AGENTS.md`, « Commandes ») : réunis les lots prêts sur une branche, compile-les ensemble, puis fusionne et pousse. Le contrôle complet tourne sur GitHub : lis son résultat, crée une issue par échec. Ne relance jamais un contrôle déjà passé sur le même code.
- Un seul banc à la fois ; jamais l'app de référence pendant un banc. Un agent `mesures` lance les bancs des lignes du tableau, un à la fois, quand rien ne compile (mainteneur, 2026-12-21).
- Tu inscris toi-même la crate dans `tools/frontieres-autorisees.txt`, une fois le dossier de l'`unsafe` fait ; le rapport de chantier le dit (DEC-086). Un sous-agent n'y écrit jamais.
- Douze sous-agents en même temps, relecteurs compris : neuf pour les specs, trois pour les bugs (mainteneur, 2026-12-22). Au plus cinq compilations à la fois. Le but : un moteur et un éditeur utilisables, pour que le mainteneur essaie l'app et fasse des retours. Compte ceux qui tournent avant d'en lancer ou d'en réveiller un ; au-delà, le suivant attend. Une autre session ne compte pas : ses messages informent seulement.
- La fenêtre d'abord (DEC-258) : les lots du chemin de la première fenêtre passent avant tout autre (places, relecteurs, contrôle complet) ; le reste de P1 continue derrière.
- On sèche ce qui est commencé (DEC-266, qui remplace DEC-261) : aucun lot ni design neuf tant que ce qui est en cours n'est pas fini, dans l'ordre du plan. Un agent place toute l'interface (fenêtre de configuration et tous les onglets, même vides ou avec des données d'exemple). Un ou deux agents corrigent tous les retours ; chaque écart a son issue GitHub jusqu'à sa fermeture. Chaque code, aperçu compris, passe sa relecture complète.
- Les specs se respectent, aperçu compris (DEC-260) : chaque consigne d'un agent qui code nomme la spec, l'étude et le design de son sujet. Avant de montrer une fenêtre ou de fusionner, compare toi-même le résultat à la spec et essaie ce que fait chaque commande.
- Un agent ne retire jamais une promesse d'un design validé : un retrait se demande au mainteneur (DEC-264).
