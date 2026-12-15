# Résumé pour décider : l'interface du moteur (`docs/design/interface-de-jeu.md`)

Demandé par questionnaire le 2026-12-11 (DEC-312). Le design est en **brouillon** (daté du 2026-11-30, accord du 2026-12-03 en §15). Il fait environ 5 000 lignes : cette page en est le sens, pas le détail.

## Ce que ça change pour vous
Toute l'interface du moteur (celle de l'éditeur, mais aussi celle de ce que vous fabriquez avec lui : un jeu, un outil de montage, un configurateur) repose sur une seule boîte à outils. Les boutons, champs, listes et menus s'écrivent **une seule fois** et servent partout. Quand rien ne change à l'écran, le moteur ne fait **rien** : ni calcul, ni dessin, ni image envoyée.

## Ce qu'il fait, en cinq phrases
1. Il garde en mémoire l'arbre des éléments affichés (bouton, texte, liste), calcule leur place et ne refait que ce qui a changé.
2. Il écrit le texte dans toutes les langues (chinois, japonais, arabe, droite à gauche) et reçoit souris, clavier, manette et toucher.
3. Il dessine par la carte graphique, avec une image gardée par tuiles : un écran immobile n'est jamais redessiné.
4. Dans l'éditeur, tout ce qui s'ouvre par-dessus (menus, listes, alertes, boîtes de fichiers) est une vraie fenêtre ou un vrai élément du système, comme une application de bureau (DEC-275).
5. Dans un jeu, en plein écran, sur console ou téléphone, ces éléments se dessinent dans l'image.

## Ce que vous verrez une fois codé
- L'éditeur qui ne consomme rien quand vous ne touchez à rien, et une vue 3D que l'interface ne ralentit jamais (DEC-039).
- Des listes de 100 000 lignes qui défilent sans accroc, un graphe de nœuds ou une ligne de temps qu'on zoome, le glisser-déposer entre fenêtres et depuis le bureau.
- Une liste déroulante qui s'ouvre sans attendre, et qui peut dépasser de la fenêtre.
- Des réglages d'accessibilité : taille du texte, contraste, daltonisme, réduction du mouvement.
- Une promesse de sécurité : une IA ne peut pas approuver à votre place une action qui fait perdre du travail (corbeille vidée, etc.). Seul un vrai appui de votre part le fait.

## Ce qu'il débloque
- **Lots** (§14) : `ui-modele`, `ui-texte`, `ui-mise-en-page`, `ui-dessin-reference`, `ui-entrees`, `ui-surfaces`, `ui-en-tete`, `ui-rangees`, `ui-saisie-texte`, `ui-surface-libre`, `ui-glisser-deposer`, `ui-dessin-carte`, `ui-accessibilite`, `ui-exemple`, puis les lots mobiles, stylet et bancs. Ils attendent aussi des lots de `presentation.md` (fenêtres, menus du système).
- **Éditeur (`editeur.md` §14)** : le pas 12 (« passage à `t3dd_ui`, famille par famille ») en dépend directement. Les sept grands composants de l'éditeur (listes, arbres, surface libre, texte long, glisser-déposer, ce qui s'ouvre par-dessus) attendent la validation de ce design (DEC-269). Le premier visible : après `ui-dessin-reference` et `ui-entrees`, l'éditeur peut montrer ses petits composants.
- Plus tard : l'interface posée dans le monde du jeu (P6b), le multijoueur local.

## En quoi il fait mieux qu'Unreal
- Au repos : **0 passage, 0 image, 0 envoi** (Unreal, même réglé au mieux, continue de travailler).
- Un changement local coûte **autant avec 1 000 éléments qu'avec 100 000**.
- Le nombre de dessins envoyés à la carte **ne dépend ni du nombre d'éléments ni du nombre d'images**.
- Aucun accroc quand un texte neuf apparaît ou quand la réserve de lettres est pleine ; liste ouverte sans créer de fenêtre.
- Aucune touche ni aucun clic perdu ou envoyé au mauvais endroit (c'est votre choix « comme Unreal », DEC-279).
- Aucun de ces chiffres n'est encore mesuré : les bancs (`ui-bancs`) les vérifieront, contre Unreal réglé au mieux (C-10).

## Les choix qui vous reviennent
Le design dit **qu'il n'a plus aucune question ouverte** (§13.4) : vos réponses (DEC-276, DEC-277, DEC-279) sont déjà versées. Ce que vous validez à la porte (§13.11) :
- **Les entrées, « comme Unreal »** : une touche de l'application passe par un court tri avant d'arriver (au pire environ une image et demie après un clic d'interface, un peu plus qu'Unreal). Recommandé et déjà accepté par vous.
- **La souris** : recommandation du design, la souris ne fait pas attendre la caméra quand une partie la tient. Deux petits cas restent « moins bien qu'Unreal » (un raccourci de manette ou de programme pendant que la caméra tourne : environ 8 ms de retard). L'autre voie, sans ces cas, ralentit la caméra.
- **Promesses d'autres plans qui changent** : la simulation et l'image attendent ce tri ; une commande d'interface prend effet en une image au lieu d'un pas.
- **Retenus sans question** (vous pouvez renverser d'un mot, table du résumé) : valider sans mesures préalables ; glisser sur un champ de nombre ; menus du jeu dessinés dans son image ; délai d'une seconde avant d'approuver une perte de travail.
- **Les téléchargements** de bibliothèques (`taffy`, `zbus`…) vous sont redemandés un par un avant chaque lot, avec nom, source et taille.

## Ce qui reste avant de pouvoir valider
- **Conformité** : faite, au moins cinq fois (2026-11-30 au 2026-12-01, dernière lecture : 2 majeurs et 3 mineurs repris par l'architecte, en brouillon). Une dernière lecture des reprises de la cinquième est à confirmer.
- **État de l'art sur internet (DEC-313)** : fait le 2026-11-30 (table du §8 : Slug, Parley, Taffy, AccessKit, WebRender, etc.), mais **avant la règle du 2026-12-11** : une revérification sous DEC-313 n'est pas faite.
- **Dérives à relire** : le design date du 2026-11-30 ; `render-graph.md` (validé le 2026-12-11) et `editeur.md` ont avancé depuis, et le dessin par la carte (`ui-dessin-carte`) attend `shaders-et-pipelines.md` et `render-graph.md`.
- Le bloc « Validation » (§16) est vide : il vous revient.
