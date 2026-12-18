# commandes — amendement 28
Index : [commandes.md](001-commandes-sommaire-et-validation.md) · [amendements](../../P1/007-pilotage-et-automatisation/README.md)

**Amendement 28 (2026-11-24, validé par DEC-233)** : ce que la relecture complète de `commandes-L4` a tranché. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un texte marqué non fiable ne peut pas sortir de sa marque : `«` et `»` du texte sont échappés avant d'être marqués, par une seule fonction, que la saisie (elicitation) et les messages d'erreur appellent aussi ; la recherche des champs à marquer descend dans `anyOf` et `oneOf` (une option d'énumération à données est marquée) | §3.3, DEC-210 |
| 2 | réglage neuf `mcp.max_message_bytes` (entier, défaut celui de `link.max_message_bytes`, 64 Mio, bornes 64 Kio à 1 Gio) : une ligne ou un corps plus long est refusé (`-32600`) sans être lu en entier ; la lecture est bornée sur les deux serveurs | §3.3, §9.4 |
| 3 | (élargit l'amendement 27 point 1) **tout** `tools/call` est servi hors de la boucle de lecture, sans liste de noms (une commande qui enveloppe une attente, `command.call` autour de `job.wait`, est couverte) ; les appels servis en même temps sont bornés par un réglage neuf `mcp.concurrent_calls` (entier, défaut 16, bornes 1 à 256), par un petit groupe de fils à nous dans le plan B (jamais un fil par appel) et par `spawn_blocking` sous `rmcp` ; au-delà, une attente est servie tout de suite avec une attente nulle, un autre appel attend sa place ; `mcp.followed_jobs` ne borne plus que les travaux suivis | §3.3, §9.4 |
| 4 | une annulation n'est inscrite qu'une fois par identifiant et tout est retiré quand l'appel rend ; une annulation qui arrive pendant l'appel de l'hôte annule le travail qu'il a lancé (relue après la fin de l'appel) ; `job.cancel` est appelé hors du verrou du serveur ; un identifiant repris annule le travail le plus récent qui le porte ; un fil d'appel qui panique rend quand même une réponse d'erreur | §3.3 |
| 5 | `answer_http` se coupe en trois : préparer (sous `&mut`), appeler l'hôte (sans rien tenir), finir : ce qui permet à `commandes-L6` de tenir l'amendement 27 point 2 | §4 |
| 6 | un `requestState` renvoyé par le client ne garde que le jeton et le nom de la commande ; la réponse vient de l'hôte, qui dit l'état de la confirmation : un état forgé ne passe jamais tel quel | §3.3, DEC-210 |
| 7 | la taille du tuyau interne et le nombre de lignes de sortie en attente sous `rmcp` sont des constantes nommées et justifiées par le protocole (pas des choix de comportement) ; la progression rendue est bornée à 1 000 ; un `tracestate` trop long est coupé par membres, pas jeté | §3.3 |
| 8 | le test de parité de la surface MCP (`parity_mcp_schemas`, C-8) tourne à l'étape `command-parity` de `tools/check.sh` (aujourd'hui aucune étape ne le lance) : `commandes-L4` y ajoute sa ligne (exception à `tools/check.sh`) ; la parité compare aussi les indications (`annotations`) au champ `hints` du catalogue | C-8, §12 |

