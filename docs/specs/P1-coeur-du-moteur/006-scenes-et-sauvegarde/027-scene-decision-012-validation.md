# scene — amendement 12
Index : [scene.md](001-scene-sommaire-et-validation.md) · [amendements](../../P1/006-monde/README.md)

**Amendement 12 (2026-11-24, validé par DEC-233)** : ce que les corrections du tour 1 de L2 ont précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `find_path`, `resolve` et `write_path` restent en lecture seule (`&self`) et n'allouent rien : la hiérarchie se parcourt par ses liens, le chemin s'écrit par fenêtres d'ancêtres sur la pile ; plusieurs lecteurs consultent un document en même temps | §4, §6 |
| 2 | l'écrivain lit le document sans le changer ; la sauvegarde (L6) appelle `Document::compact()` avant d'écrire ; après une modification, le compactage se fait de lui-même dès que la place morte dépasse la place vivante ; une référence rendue par le document vaut jusqu'au changement suivant (le compactage renumérote) | §6 |
| 3 | `set_component` rend `Replaced { blocks, fields }` (ce qu'il retire, que l'annulation de L5 remet) ; `set_order` rend si la clé a changé ; `order_key_for` prend `&mut self` et peut rendre `Renewed` (les clés des frères à égalité, lues par `renewed_order_keys()`) ; `order_key_between` rend un `OrderPlacement` ; `set_order` refuse une clé hors de l'alphabet | §4 |
| 4 | une clé d'ordre comme `b0`, qui n'a pas de tête entière complète, se traite par ses octets | §8 |
| 5 | précise l'amendement 11 point 9 : quand aucune clé ne tient avant la borne haute, la suite renouvelée englobe les frères de la borne haute jusqu'à trouver de la place (sans borne haute, il y en a toujours) ; les n clés neuves se répartissent par bissection entre les bornes (longueur de l'ordre du logarithme de n) | §3.8, §8 |
| 6 | précise le point 3 : `Renewed` porte toutes les clés renouvelées, celles des frères à égalité et celles des groupes englobés (point 5) ; une clé que le moteur fabrique est toujours dans l'alphabet : une borne basse gardée hors de l'alphabet (`a_1`) se coupe à son premier caractère interdit, remplacé par le plus petit chiffre supérieur (`aa`), sinon `Tied` ; `order_key_for` ne renouvelle rien sous un parent en lecture seule (il refuse d'abord) | §4, §8 |
| 7 | précise le point 2 : une copie partage avec sa source les textes de ses blocs gardés, champs inconnus et commentaires ; ces textes partagés ne comptent pas comme place morte quand l'un des deux objets est retiré ou remplacé (la marque est levée par le compactage) : un coller suivi d'une annulation ne déclenche pas de compactage | §6 |

