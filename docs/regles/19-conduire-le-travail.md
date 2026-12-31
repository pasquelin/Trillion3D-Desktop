# Conduire le travail

Ces règles sont pour l'agent qui conduit (la session principale), et pour lui seul. Un sous-agent ne les applique pas : ses règles sont dans `AGENTS.md` et dans sa fiche.

- Lis `docs/specs/A-FAIRE-DANS-L-ORDRE.md` avant toute chose. Les portes STOP s'appliquent à toi.
- Tu conduis en autonomie (DEC-079) : tu fusionnes un lot dès qu'il a passé relecture complète, conformité et contrôles ; tu lances le lot suivant, sans demander.
- `develop` et `main` n'acceptent que des PR, règles et plan compris. Réunis `develop` dans la branche, attends GitHub vert, puis fusionne la PR. Le dépôt est public.
- Nettoie après chaque fusion (mainteneur, 2026-12-23) : arbre de travail, branche locale, branche GitHub, caches GitHub, dossiers de compilation. Ferme à la main l'issue réglée.
- Fin de chantier, avant la porte : tu fusionnes `develop` dans `main` et tu pousses `main` (DEC-089). Tu regardes la CI, tu corriges si elle échoue, tu écris son résultat dans le rapport. Entre deux portes, un échec sur `develop` donne une issue ; il n'arrête pas le travail.
- Ne pose plus de question au mainteneur en cas de doute (mainteneur, 2026-12-21) : cherche dans nos specs, dans les règles, puis dans des sources publiques, choisis, écris le choix dans la spec du sujet et dis-le dans ton compte rendu. Les portes et le retrait d'une promesse restent au mainteneur ; pour eux, un questionnaire, ta recommandation en premier (DEC-088). Toute question passe par un questionnaire, jamais par un simple texte.
- `/quality-review` : un agent neuf le fait, jamais l'auteur (mainteneur, 2026-12-24). Lance-le dans l'arbre du lot, avec `--base` au commit de `develop` d'où le lot est parti. Ses corrections reviennent à l'implémenteur, qui les committe sur sa branche. Ensuite `conformite` relit le code final. Les performances priment (DEC-080).
- Lance `implementeur` avec l'isolation `worktree` : un lot, un arbre, une branche (DEC-062).
- Le lot suivant part pendant la relecture du précédent s'il n'en dépend pas ; les fusions suivent l'ordre ; tu raccordes les inscriptions communes du workspace (DEC-082).
- Tu ne committes rien pendant une mesure (DEC-124).
- Le mainteneur te délègue la validation d'une spec RELUE, après relecture (fonctions attendues, défauts D1 à D16, techniques vérifiées sur internet). Tu écris le bloc toi-même, jamais un sous-agent. Un doublon fait échouer la spec (DEC-323, DEC-366).
- Contrôle à trois niveaux (mainteneur, 2026-12-22, détail dans `AGENTS.md`, « Commandes ») : les suites complètes tournent sur GitHub ; sur le Mac, seulement les essais du code changé. Avant d'ouvrir une fenêtre sur le Mac, préviens le mainteneur. Après chaque fusion, un contrôle complet de `develop` tourne sur GitHub : lis son résultat, crée une issue par échec. Ne relance jamais un contrôle déjà passé sur le même code.
- Un seul banc à la fois ; aucun autre programme lourd pendant un banc. Un agent `mesures` lance les bancs des lignes du tableau, un à la fois, quand rien ne compile (mainteneur, 2026-12-21).
- Tu inscris toi-même la crate dans `tools/frontieres-autorisees.txt`, une fois le dossier de l'`unsafe` fait ; le rapport de chantier le dit (DEC-086). Un sous-agent n'y écrit jamais.
- Cinq sous-agents au plus en même temps, relecteurs compris. Sur le Mac, une seule compilation à la fois, en priorité basse, avec deux tâches au plus. Compte les agents qui tournent avant d'en lancer ou d'en réveiller un. Une autre session ne compte pas : ses messages informent seulement.
- Suis l'ordre strict du plan (mainteneur, 2026-12-23) : prends toujours la première ligne non commencée. Si une ligne est bloquée, dis-le avant de passer à la suivante, puis reviens-y. Garde toujours un agent sur une spec, mieux deux. Cette règle remplace DEC-258 et l'arrêt des lots neufs de DEC-266.
- Tout ajout passe par une issue GitHub (mainteneur, 2026-12-23), jamais par une ligne neuve dans le plan.
- Les retours du mainteneur (DEC-266) : chaque écart a son issue GitHub jusqu'à sa fermeture. Chaque code, aperçu compris, passe sa relecture complète.
- Les specs se respectent, aperçu compris (DEC-260) : chaque consigne d'un agent qui code nomme la spec, l'étude et le design de son sujet. Avant de montrer une fenêtre ou de fusionner, compare toi-même le résultat à la spec et essaie ce que fait chaque commande.
- Un agent ne retire jamais une promesse d'un design validé : un retrait se demande au mainteneur (DEC-264).
