# presentation — amendement 1
Index : [presentation.md](011-presentation-sommaire-et-validation.md) · [amendements](../../P2/011-presentation-et-latence/README.md)

**Amendement 1 (2026-11-29)** : les lignes 1 à 8 portent au corps du design les huit réponses du
mainteneur aux questions du §13.4 (**validées par DEC-251**, toutes par l'option (a), la
recommandée) ; la ligne 9 dit ce qu'elles demandent aux autres designs et à la règle 05 ; la
ligne 10 dit en entier ce qui bouge face au design validé. Le statut et le bloc « Validation » ne
changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | Question 1 (a) : winit gardé ; une touche datée à sa réception, l'heure du système là où un chemin natif la donne (Windows, Apple), chaque chiffre disant quelle heure il porte ; l'heure de winit prise dès qu'une version la publie ; nos propres couches de fenêtres écartées | §11, §13.1, §13.4 |
| 2 | Question 2 (a) : `vendor_latency` pris par défaut pour l'hôte « jeu » ; `vendor_latency.mode = auto` prend l'outil du fabricant quand le pilote l'offre (extensions de Vulkan) ou que sa bibliothèque, livrée avec le pilote, a sa licence lue (Direct3D 12), `engine` sinon ; la ligne de la table des modules de `core.md` est demandée | §3.3, §9, §13.4, §13.6, §14 (`basse-latence-L1`) |
| 3 | Question 3 (a) : le seuil de C-7, médiane au plus 1,5 T et p99 au plus 2,5 T, sur la machine de mesure, à la caméra, une image en vol, à la cadence de l'écran, la borne calculée du moteur étudié publiée à côté ; la ligne de C-7 de la règle 05 est demandée. Le renvoi du défaut de `follow_sim` à « la question 3 », faux, devient TM-P1 | §2, §12, §13.4, §13.6 |
| 4 | Question 4 (a) : XeLL et GameInput pas en P2 ; la question se rouvre quand une machine Windows de mesure existe et que leurs licences sont lues (**pour GameInput, remplacée par DEC-268 le 2026-11-30 : GameInput dès P2, amendement 12** ; XeLL reste hors de P2) | §3.15, §6, §8, §10, §11, §13.1, §13.4, §14 (`basse-latence-L1`) |
| 5 | Question 5 (a) : `libudev` admise comme une bibliothèque du système (DEC-061 vise les crates livrées), dite au rapport de P2 ; la lecture des manettes en Rust sûr sous Linux, option (b), non retenue | §6, §10, §13.1, §13.4, §14 (`entrees-L3`) |
| 6 | Question 6 (a) : l'écart sur la caméra relue par la carte est accepté pour la porte de P2 ; `presentation-L4` lit les règles et allume le chemin s'il gagne (B3) | §13.1, §13.4 |
| 7 | Question 7 (a) : DEC-242 n'est pas étendue ; les quatre crates-frontière de ce design attendent la porte de P1 | §13.4, §14 |
| 8 | Question 8 (a) : la liaison d'OpenXR se fait dans les crates-frontière de Vulkan et de Direct3D 12 de `gpu.md`. `t3dd_openxr_bridge` ne garde que le chargeur, l'instance et la boucle d'images (FX1, FX2, FX4) ; FX3 (la session) et FX5 (la chaîne d'images) sont retirées, numérotation gardée ; PX2, PX3 et PX5 sont retirées, numérotation gardée, et passent à l'audit de `gpu.md` ; PX6 dit l'ordre de destruction entre les deux crates ; l'essai `xr_session_refused_until_audited` passe à `gpu.md` ; `openxr-pont-L1` et `xr-L1` attendent l'amendement de `gpu.md` et ses lots | §3.17, §8, §10 (dépendances, recoupement, fonctions, audit, comptes), §12, §13.2, §13.4, §13.6, §14 |
| 9 | **Ce que les réponses demandent ailleurs**, textes proposés dans le compte rendu de l'architecte, à verser par l'agent qui conduit : à `gpu.md`, la liaison d'OpenXR (réponse 8) ; à `core.md`, la ligne `vendor_latency` dans la table des modules pris par défaut (réponse 2) ; à `docs/regles/05-criteres-chiffres.md`, le seuil de C-7 (réponse 3) ; `libudev` au rapport de P2 (réponse 5). Les demandes du §13.6 d'avant la validation restent telles quelles | §13.6 |
| 10 | **Ce qui bouge face au design validé**, en entier : (a) un module de plus pris par défaut dans un jeu, `vendor_latency` ; (b) C-7 a un seuil ; (c) 15 fonctions natives au lieu de 17, 49 préconditions au lieu de 52, aucune `non tenue` au lieu de 2, 30 `non vérifiées` au lieu de 31 (FX3, FX5, PX2, PX3, PX5 retirées, passées à `gpu.md`) ; (d) un essai sort des lots de ce design (`xr_session_refused_until_audited`, à `gpu.md`) ; (e) aucun réglage, aucune commande, aucune constante, aucun lot de plus ou de moins ; aucune question neuve ; aucun chiffre mesuré | toutes les sections citées |

