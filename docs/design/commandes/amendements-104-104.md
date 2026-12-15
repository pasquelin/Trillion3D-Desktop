# commandes — amendements 104-104
Index : [commandes.md](../commandes.md)

**Amendement 104, « Le canal du journal des commandes nommé une fois »** — **à valider par le mainteneur (questionnaire).** (2026-12-15 ; écrit par l'implémenteur de `lot/doublons-51-canaux`, parti de `develop` à `7d2d2706c`, pour la chasse aux doublons (le nom d'un canal du journal écrit une seule fois) ; numéro vérifié libre le 2026-12-15 sur `develop`, sur toutes les branches locales (`lot/doublons-50-moities` compris) et dans les fichiers des arbres de `.claude/worktrees/` ; jumeaux, qui se citent tous : `core.md` amendement 102, `frame.md` amendement 59, `ordonnanceur.md` amendement 78, `reglages.md` amendement 65, `commandes.md` amendement 104, `gpu.md` amendement 71 ; **aucune promesse retirée** (DEC-264), aucun réglage neuf, aucun code d'erreur neuf, aucune commande neuve, aucun `unsafe`, aucune dépendance neuve ; **aucun texte écrit ne change** : le journal, les réponses et les messages gardent les mêmes octets). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **`t3dd_command::codes::CHANNEL`** (neuf, public, `&str = "command"`, dans `codes.rs`, à côté de `LINK_CODES_OWNER`, l'autre nom que la crate donne aux hôtes) : le canal du journal des commandes. Il vit dans `codes` et non à la racine parce que `lib.rs` était tenu par un autre lot de la session ; une réexportation à la racine pourra suivre. L'enregistrement de `record.rs` le prend (`crate::codes::CHANNEL`) ; `t3dd_process_transport` (5 enregistrements) et la façade (`FOUNDATION_CHANNELS`) aussi (`core.md` amendement 102) ; l'essai `tests/l4_jobs.rs` de `t3dd_tasks` le lit | `crates/t3dd_command/src/codes.rs`, `src/record.rs` |
| 2 | **Laissé, et pourquoi** : l'enregistrement de `jobs.rs` (ligne de la panique d'un travail), fichier tenu par un autre lot de la session, qui le reprendra par `crate::codes::CHANNEL` | — |
| 3 | **Coût** : aucun ; une constante, rangée telle quelle dans le `static` de chaque site | §6 |

**État de l'art (DEC-313)** : sans objet, aucun algorithme ni méthode neufs (des constantes nommées une fois ; `journal!` prenait déjà son canal par une expression constante, `$channel:expr`, rangée telle quelle dans le `static` de son site : rien ne change au chemin d'une image).
