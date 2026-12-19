# L'accord avec `gpu.md` : le puits du lien garde l'image la plus récente

Spec : [`001-mires-sommaire-et-validation.md`](../001-mires-sommaire-et-validation.md) · amendement 4 de cette spec.

**Précision (2026-11-29)** : accorder ce design au amendement [`008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite`](008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite.md) de `gpu.md` (ligne 1, et ses
retouches, ligne 17), que sa conformité a demandé. Sous Apple, **le puits du lien garde l'image la
plus récente** : le délégué de la frontière y met chaque mise à jour par `force_push` dans une
`ArrayQueue` d'une place partagée avec la surface ; si la place était prise, l'image d'avant, dont
l'échéance est passée, est lâchée sans présentation sur le fil principal et comptée par la
surface (`link_replaced`) ; `link_update` la prend par `pop`. Avant : un canal d'une place
(`try_send`, `try_recv`) gardait la plus ancienne et refusait la neuve. Ce que cela change ici :
§3.6 (le fil principal, le délégué, l'arrivée de l'image, et **pendant un prêt**, où chaque mise à
jour qui arrive remplace celle qui attendait au lieu d'être lâchée), §5 (la table des fils et celle
des réveils), §6 (ce que paie une image :
une comparaison-échange et, place prise, la libération de l'image remplacée sur le fil principal,
un `pop` sur le fil de présentation, ni allocation ni verrou, **le même coût** qu'avant), §11
(l'alternative d'un fil qui attendrait sur un canal à la place du puits, écartée comme avant), §12
(le port `LinkUpdates` de l'essai : une file d'une place où la plus récente gagne). Ce que le
joueur y gagne, sous macOS : une période d'écran de latence de moins chaque fois que le fil de
présentation prend une mise à jour de retard. Vulkan et Direct3D 12 n'ont pas de lien qui livre des
images : rien n'y change. Aucun réglage, aucun essai, aucun code de refus, aucune dépendance neufs
dans ce design ; aucun lot ne change. Le statut et le bloc « Validation » ne changent pas.
