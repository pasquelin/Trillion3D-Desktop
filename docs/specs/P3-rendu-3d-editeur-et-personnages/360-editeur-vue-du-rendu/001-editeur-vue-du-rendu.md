# 360 — `editeur-vue-rendu`

- **Famille** : P3b
- **État** : PREMIÈRE PARTIE FAITE (fusionnée le 2026-12-23) ; le reste est sous « Pas encore fait »
- **Ce que c'est** : pas 10

## Ce que le pas apporte

Le module `render` dessine la scène de l'éditeur sur la carte, dans la vue, sous l'interface.
La règle est au §3.10 de l'architecture de l'éditeur et au §3.20 du rendu de la scène.

1. La vue s'ouvre avec le panneau, le suit à chaque image, et se ferme avec lui. La carte reprend alors la
   mémoire de la vue et de la scène.
2. L'éditeur porte ses objets dans le monde du moteur. Un objet qui a une forme est une boîte de sa taille et
   de sa couleur. Un objet caché, supprimé ou annulé suit au pas suivant.
3. La piste principale est en pause. `editor_display` lui fait jouer un pas après un changement, un seul à la
   fois. Un pas refusé parce qu'un autre contrôle tient la piste est redemandé. Au repos, il n'en demande
   aucun.
   Une scène du rendu ne lit le monde que par un pas joué après l'inscription de son consommateur. Le rendu
   donne donc un numéro à chaque publication complète qu'il attend (`SceneReport::publication_asked`).
   `editor_display` doit un seul pas à chaque numéro. La règle vaut pour une vue rouverte, une sortie refaite
   et des enregistrements perdus. Un objet refusé ou une carte pleine ne donne aucun numéro à chaque image.
   La même liste d'objets donnée de nouveau ne doit aucun pas : la fenêtre la redonne quand la vue passe du
   processeur au moteur.
   Le rendu relit la fin de l'image qui porte la scène, car personne ne la lui dit.
   En retard de plus de `render.scene.retry_least_ms`, il croit l'image perdue : il en demande une autre, puis relit
   de plus en plus rarement.
4. Le processeur dessine la vue jusqu'à l'image du moteur qui a tous les objets. Le passage ne montre donc
   aucune image vide.
5. Pendant un changement de taille, la vue est dessinée à la taille de sa place, dans la même image.
   Le repère des axes et la ligne de la caméra n'ont pas de fond : la vue se voit derrière eux. Les barres
   d'outils ont leur ombre et leurs coins ronds sur la vue.
6. `render` éteint ou rallumé change le dessinateur tout de suite.
7. Quand le moteur ne peut pas dessiner, le journal de l'éditeur dit la cause et quoi faire.
8. Le moteur dessine la grille du sol, les axes, le contour de l'objet choisi et les poignées (lot `rendu-aides`,
   402).

## Pas encore fait

Ces promesses restent dues. Aucune n'est retirée.

- **Les lumières de la scène** : la vue prend la lumière simple des réglages du rendu.
- **`--self-test` et `--snapshot`** : ils lisent l'image de l'interface, donc encore la vue du processeur.
- **La mémoire rendue à la fermeture** : une image compilée remplacée reste tenue par la boucle d'image, donc ses
  tableaux aussi. Le rendu les redemande de plus en plus rarement (`render.scene.retry_least_ms` à
  `retry_most_ms`). C'est l'issue #242.
- **L'image perdue par une faute** : la boucle d'image demande alors une publication complète sans le dire à
  personne. Sur une piste en pause, le dernier changement attend le suivant. C'est l'issue #250.
- **Le retrait de la vue provisoire** (§3.10) : elle attend les lumières de la scène, `--self-test` et `--snapshot`.
- **L'essai « aucune allocation » sur l'image complète de l'éditeur** : seuls ses morceaux ont leur essai (la
  caméra tenue et ses images, la liste des objets, leur suivi).


## Rapport

**Première partie, 2026-12-23.** Le moteur dessine la scène dans la vue de l'éditeur, sous l'interface.

- **Relecture complète** : faite deux fois par un agent neuf, sur le lot puis sur sa correction.
- **Défaut trouvé à l'essai** : la vue restait vide. Le rendu s'inscrivait après le dernier pas joué de la piste en
  pause. Le numéro de publication demandée (point 3) le corrige.
- **Contrôle du lot** : vert sous Linux, macOS et Windows. Conformité, verrous des bancs et valeurs en dur : verts.
- **Sur une vraie carte (Metal)** : `sealed-draw`, 129 essais réussis, aucun échec. L'éditeur, ouvert six fois, a dessiné
  la scène six fois. Au repos, il ne présente aucune image.
- **Défauts connus** : issue #251 (trois cas rares, lus dans le code), #242 et #250.

**L'interface mélangée sur la vue, 2026-12-23.** Le rapport est dans la spec 359 : même lot, mêmes contrôles.
