# reglages — amendements 65-65
Index : [reglages.md](../reglages.md)

**Amendement 65, « Le canal du journal des réglages nommé une fois »** — **à valider par le mainteneur (questionnaire).** (2026-12-15 ; écrit par l'implémenteur de `lot/doublons-51-canaux`, parti de `develop` à `7d2d2706c`, pour la chasse aux doublons (le nom d'un canal du journal écrit une seule fois) ; numéro vérifié libre le 2026-12-15 sur `develop`, sur toutes les branches locales (`lot/doublons-50-moities` compris) et dans les fichiers des arbres de `.claude/worktrees/` ; jumeaux, qui se citent tous : `core.md` amendement 102, `frame.md` amendement 59, `ordonnanceur.md` amendement 78, `reglages.md` amendement 65, `commandes.md` amendement 104, `gpu.md` amendement 71 ; **aucune promesse retirée** (DEC-264), aucun réglage neuf, aucun code d'erreur neuf, aucune commande neuve, aucun `unsafe`, aucune dépendance neuve ; **aucun texte écrit ne change** : le journal, les réponses et les messages gardent les mêmes octets). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **`t3dd_settings::CHANNEL`** (neuf, public, `&str = "setting"`, à la racine de la crate) : le canal du journal des réglages, un autre nom que `commands::SETTING_MODULE` qui se trouve être le même mot, comme `t3dd_ecs::CHANNEL`. Ses 6 enregistrements le prennent (`crate::CHANNEL`), et les essais qui écrivent (un site de `journal!`) sur ce canal ou le lisent (`tests/commands_calls/player.rs`, `tests/registry/judged.rs`) ; la façade le liste dans `FOUNDATION_CHANNELS` (`core.md` amendement 102) ; `t3dd_frame` l'écrit (`service/nodes.rs`) et le lit dans ses essais (`frame.md` amendement 59) | `crates/t3dd_settings/src/lib.rs` et les fichiers des réglages |
| 2 | **Coût** : aucun ; une constante, rangée telle quelle dans le `static` de chaque site | §6 |

**État de l'art (DEC-313)** : sans objet, aucun algorithme ni méthode neufs (des constantes nommées une fois ; `journal!` prenait déjà son canal par une expression constante, `$channel:expr`, rangée telle quelle dans le `static` de son site : rien ne change au chemin d'une image).
