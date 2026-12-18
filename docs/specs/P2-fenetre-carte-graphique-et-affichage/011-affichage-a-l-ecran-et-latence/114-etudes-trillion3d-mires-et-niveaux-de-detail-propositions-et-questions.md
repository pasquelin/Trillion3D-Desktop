# Trillion3D : les mires, et le compilateur d'assets pour les niveaux de détail — partie 3/3
Index : [trillion3d-mires-et-niveaux-de-detail.md](111-etudes-trillion3d-mires-et-niveaux-de-detail.md)

## 4. Propositions et questions

> Les `EX-#` sont des **propositions**. Les limites du web sont des règles de l'export. Une valeur de Trillion3D est un indice à mesurer en natif.

**EX-1.** Proposition : qu'une mire soit un petit monde fait par du code, sans asset, dont la bonne image est connue, avec deux phrases (ce qu'elle montre, ce qu'est une bonne image), et une preuve qui échoue si le problème revient ; un défaut trouvé sans mire reçoit sa mire avant la correction. Origine : `Motor/docs/TESTS.md:208-213`.

**EX-2.** À peser : une même mire jouable à l'œil (une page, avec ses curseurs) et par la preuve (le banc), le même code des deux côtés. Origine : `chart.ts:5-8`.

**EX-3.** À peser : pour chaque histoire gardée par le moteur (lissage, lumière indirecte, ombres en cache, reflets, ombre de contact, brouillard volumétrique), une mire de traînée isolée, plus une mire de la rue qui les juge ensemble ; la signature de l'objet est une teinte ou une obscurité qu'une seule passe peut laisser.

**EX-4.** Proposition : fixer pour les traînées le même ordre du mainteneur (zéro image de retard à suivre un mobile) et lire dans le moteur le nombre d'images d'oubli, jamais le fixer dans la mire.

**EX-5.** À peser : jouer chaque mire de traînée à plusieurs cadences (basse, moyenne, haute, celle de la fenêtre de l'éditeur), à plusieurs vitesses de moins d'un pixel par image à plus que l'objet, et dans un régime où la résolution de rendu varie en plein mouvement.

**EX-6.** Proposition : jouer à un niveau de qualité nommé, jamais à la sélection automatique, et dire en première ligne de chaque rapport à quel niveau les mondes ont été dessinés.

**EX-7.** À peser : un plancher A/A (deux parties du même chemin se comparent entre elles : zéro attendu) et des seuils qui ne font que **baisser** (marge de départ d'un indice à mesurer : 5 % + 0,002).

**EX-8.** Proposition : une preuve de coût qui **compte le travail** envoyé par chaque passe plutôt que de mesurer un temps, avec trois règles : rien au repos, rien sur une vue vide, rien qui grandisse plus vite que le contenu ; chaque règle nommée et jouée sur un monde de même taille.

**EX-9.** À peser : une preuve de cadence jouée sur la **présentation réelle** à l'écran (intervalle entre images présentées, attente du GPU), à des paires de charges GPU et CPU ; les nombres d'intervalle seuls disent le battement. Un indice : trois niveaux de chaque curseur (rien, moitié d'un rafraîchissement à 60 Hz, au-delà d'un rafraîchissement à 30 Hz).

**EX-10.** À peser : pour les niveaux de détail d'un objet, une mire où le saut est **mesuré** (différence entre deux images consécutives comparée au mouvement seul), avec des cas de non-régression pour les fissures, les coutures, les éléments minces, la sphère gelée.

**EX-11.** À peser : pour le HLOD, une mire de quartier où chaque cellule porte une couleur propre pour qu'une cellule manquante ou un mauvais mandataire se voie, avec des coutures qui traversent les bordures, des intérieurs éclairés derrière des fenêtres, des choses fines qu'un mandataire perd d'abord, et un test de la conduite rapide où les cellules doivent arriver à temps.

**EX-12.** À peser : une mire dure n'a de valeur que si elle a **sa preuve** ; ne pas répéter le retard du moteur web, où les mires dures n'ont pas encore de preuve. Chaque mire du natif livrée avec son pass/fail chiffré.

**EX-13.** Proposition : un compilateur d'export qui construit chaque acteur de HLOD des objets d'origine de sa cellule, avec une clé de cellule par contenu qui exclut la mémoire et les fils, et qui ne refait que la cellule changée et les cellules au-dessus.

**EX-14.** À l'export web : ce que le navigateur ne tient pas se réduit à l'export (par exemple, une liaison de stockage unique pour la cuisson d'une coque, des atomiques 64 bits absents), jamais dans le natif. Le natif n'est pas bridé par ces limites (T3D-3).

**EX-15.** Proposition : une mire de la cadence de l'aperçu de l'éditeur, jouée en plein écran avec deux curseurs de charge (GPU et logique), puisque le mainteneur demande de mesurer en plein écran (DEC-285) ; la mire de cadence du moteur web est le modèle de la forme, pas de la valeur.

**EX-16.** À peser : le compilateur du moteur web peut être **lancé comme un programme séparé** (DEC-077) pour donner un HLOD à un monde de test sans que nous écrivions le nôtre tout de suite ; aucune de ses crates ne s'importe.

**Q-1.** Le natif a-t-il, comme le moteur web, un mode de rendu **de référence** (échelle 1, plusieurs échantillons, aucune histoire) pour fournir les images de vérité des mires ? Sinon, quelle référence ? Le moteur web l'a et s'en sert partout.

**Q-2.** Combien de niveaux de qualité nommés le natif aura-t-il, pour que les mires disent « à quel niveau » et que chaque passe ait une loi d'oubli lue dans le moteur ?

**Q-3.** La bascule du HLOD du natif est-elle une distance ou une erreur projetée ? Le moteur web décide par la distance et un seuil de grille (reprise) ; la logique « une seule règle d'erreur pour tout » vaut-elle mieux ? La mire du quartier doit pouvoir répondre.

**Q-4.** Le natif aura-t-il un moyen de mesurer **le temps de présentation à l'écran** (l'intervalle entre images vues) en banc, sans navigateur ? C'est ce que le moteur web ne peut pas faire par lots (`cadenceCheck.ts:1-5`).

**Q-5.** Qui écrit les mires dures du natif avant leur preuve ? Le moteur web les juge à l'œil, faute de preuve (`hard.ts:15-17`).

**Q-6.** Faut-il demander à la session du moteur web (l'autre session du mainteneur, qui travaille sur « les mires à 60 images par seconde ») : (a) quelles sont les **huit chemins de la mission** de fantômes, leurs fichiers de seuils, et les valeurs de ces seuils ; (b) que couvre « 60 images par seconde » dans la mire de cadence et dans le régime page de la preuve fantôme ; (c) quelles mires dures ont maintenant leur preuve de budget ?

**Q-7.** Quelle part des licences des dépendances directes marquées `[à vérifier]` (`meshopt`, `ufbx`, `image`, `rayon`, `serde_json`, `sha2`, `yaml-rust2`, `memmap2`, `libc`) et des dépendances transitives passerait notre `deny.toml` ? Une lecture de `Cargo.lock` est à faire avant tout usage du compilateur comme outil de notre export.
