# commandes — amendement 101
Index : [commandes.md](001-commandes-sommaire-et-validation.md) · [amendements](README.md)

**Amendement 101, « Un sujet nommé par le chemin de sa constante (note jumelle) »** — **Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.** (2026-12-14 ; écrit par l'implémenteur de `lot/doublons-41-petits-sujets`, parti de `develop` à `02e62ecdc`, pour la chasse aux doublons ; numéro vérifié libre le 2026-12-14 sur `develop`, `origin/develop`, toutes les branches locales et tous les arbres de travail : 98 est le plus haut de `develop`, **99 est tenu par la branche `lot/commandes-L6`**, **100 par la branche `lot/doublons-43-charge-evenements`** ; note jumelle de `core.md` amendement 89 point 3 bis, qui porte le détail ; **aucune promesse retirée** (DEC-264), aucun réglage, code d'erreur, commande ni dépendance neufs, aucun `unsafe`). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **`#[event_topic(name = <chemin>)]`** : un sujet prend aussi le chemin de la constante de son nom, comme `#[command_set(module = <chemin>)]` (amendement 98 point 6) ; le texte écrit (`name = "…"`) reste la forme des autres sujets. Deux sujets d'un ensemble dont l'un est nommé par un chemin sont comparés par une assertion constante (`grammar::same_text`), le gel du registre refusant toujours un nom en double. Détail : `core.md` amendement 89 point 3 bis | `crates/t3dd_command_macros/src/{attrs,set}.rs` |
| 2 | **`grammar::check_topic_name` devient une fonction constante**, sans changer ce qu'elle dit : l'ensemble vérifie avec elle, à la compilation, le nom d'un sujet nommé par un chemin. `grammar` réexporte `t3dd_base::same_text`. Détail : `core.md` amendement 89 point 3 bis | `crates/t3dd_command/src/grammar.rs` |
| 3 | **Ce qui change de visible** : rien, sinon le refus d'un nom de sujet hors de la grammaire, qui cite désormais les quatre segments admis. **Coût** : aucun à l'exécution | §9.3 |

**État de l'art (DEC-313)** : le détail et ses sources sont dans `core.md` amendement 89. La comparaison de deux textes dans une constante passe par une boucle sur les octets : `PartialEq` n'est pas encore une méthode constante stable (vérifié le 2026-12-14 avec rustc 1.100 : « `PartialEq` is not yet stable as a const trait », suivi https://github.com/rust-lang/rust/issues/143874). **Défauts évités** : D16 ; les autres sans objet.

