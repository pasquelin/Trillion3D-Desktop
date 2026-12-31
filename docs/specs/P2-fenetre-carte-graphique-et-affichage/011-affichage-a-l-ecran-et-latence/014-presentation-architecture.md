# presentation — 3. Architecture … 3.6 Les fils : qui reçoit, qui présente, qui parle au système de fenêtres (partie 1/4)
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

```text
 fil principal (t3dd-window, attaché « Main ») ── la boucle des événements du système (winit), et seulement ce que le système y exige
   │  chaque événement : daté, copié dans un enregistrement de 64 octets, poussé dans son anneau (aucune allocation à nous)
   │  demandes de fenêtre (créer, régler, détruire) reçues par une file, appliquées entre deux tours
   │  sous Apple, aussi : rappels de GameController, mises à jour du lien d'affichage (le délégué de la frontière Metal :
   │  dépôt dans le puits, puis unpark du fil de présentation), appels de la couche (création et pose du lien, taille,
   │  destruction) sur la surface prêtée par le fil de présentation, réglages du lien par son contrôle, sans prêt
   ▼
 anneaux d'entrée, un par producteur, un seul écrivain chacun ◄── fil des manettes (t3dd-input-pad, là où gilrs sert : Linux ; le repli de Windows)
   │                                                              ◄── fil des entrées brutes (Windows, t3dd-input-raw)
   │                                                              ◄── GameInput (Windows), lu par le fil des entrées brutes à l'arrivée de chaque lecture, datée par le système
   │                                                              ◄── en repli seulement (GameInput absent) : XInput, lu par ce fil juste avant chaque frontière de pas et chaque départ d'image
   │                                                              ◄── rappels de GameController (Apple, sur le fil principal)
   │                                                              ◄── injection par commande (input.event.simulate, file à plusieurs écrivains)
   │  + sommes monotones des axes et tableau des derniers états (lecture sans verrou, sans consommer)
   ├────────────► frontière de chaque pas (nœud 1 de 002-boucle-d-image/001-frame-sommaire-et-validation.md) : la carte d'entrées → commandes de jeu datées du pas
   └────────────► début de chaque image (lot d'image) : InputSinceBoundary → présentation tardive (caméra, visée)

 fil de présentation d'une fenêtre (t3dd-present-<n>, dédié, « Sleeping »)
   attend le signal de l'écran (borné) ─► départ tardif (dort seulement si l'attente mesurée le permet) ─► réveille le conducteur
   reçoit « image N soumise » ─► acquiert (borné) ─► GpuSurface::present ─► lit les heures d'affichage ─► marqueurs
   possède la GpuSurface (010-carte-graphique/001-gpu-sommaire-et-validation.md) ; la recrée hors de l'image ; la prête au fil principal pour les appels de la couche d'Apple

 conducteur (002-boucle-d-image/001-frame-sommaire-et-validation.md, fil dédié dès qu'il y a une fenêtre) ── demande à l'étage de sortie (PresentStage) si une image est due
```

Cinq idées portent le design.

1. **Le fil principal reçoit, et ne fait que ce que le système y exige.** Sur toutes les
   plateformes, la boucle des événements du système tourne sur le fil principal. C'est un
   **choix**, pour une règle unique : winit l'impose sous macOS, iOS et Android, et le permet
   ailleurs sur un autre fil par une option (W3) ; une seule règle partout évite deux manières de
   parler aux fenêtres (l'autre voie est au §11, avec son coût). Ce fil ne fait aucun travail du
   jeu : un événement est daté à sa réception par un fil qui dormait. Il partage pourtant son
   temps avec ce que le système met sur lui (sous Apple : rappels de GameController, lien
   d'affichage, appels de la couche ; partout : demandes de fenêtre, relectures des écrans) ; la
   table du §3.6 le dit, et B6 mesure le temps qu'il passe hors de la réception. Traiter une
   partie des événements **après** la simulation de l'image est interdit (LAT-R3).
2. **Des anneaux à un seul écrivain, deux lecteurs à curseurs distincts.** Chaque producteur
   écrit dans son anneau, sans verrou ; la frontière des pas consomme les événements (chacun
   agit une fois sur la simulation) ; le début de l'image lit **sans consommer** les sommes
   des axes et les derniers états (la caméra). Deux lecteurs, aucune contention.
3. **L'entrée est échantillonnée là où elle sert.** Pas de « pompage » unique en début
   d'image : la simulation lit à **sa** frontière, juste avant d'appliquer les actions du pas ;
   l'affichage relit au début de l'image, puis juste avant la soumission.
4. **Le rythme vient de l'écran, pas d'un sommeil.** Le fil de présentation attend le signal
   que donne la plateforme (lien d'affichage, objet d'attente, attente de présentation,
   chorégraphe), décale le départ de l'image du travail prévu, et réveille le conducteur ; le
   conducteur ne dort jamais sur un minuteur pour une image quand un signal de l'écran existe.
5. **Tout ce qui attend est borné, compté, et sur un fil qui a le droit d'attendre.** Aucun
   worker de l'image n'attend ; le fil de présentation attend, toujours avec un délai, et le
   dit quand il dépasse.

