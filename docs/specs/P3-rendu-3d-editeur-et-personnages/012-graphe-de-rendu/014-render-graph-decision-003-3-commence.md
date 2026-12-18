# render-graph — amendement 3, suite 3
Index : [render-graph.md](001-render-graph-sommaire-et-validation.md) · [amendements](../../P3/012-render-graph/README.md)

**Alternatives rejetées.** (A) **Annuler à chaque demande, commencé ou non** (la lecture littérale de
l'amendement 1 point 11 (3) ; `Flow.collectLatest` de l'état de l'art) : une suite de demandes plus rapide qu'une compilation n'en laisse aboutir
aucune, la forme ne change jamais pendant un glissé (famine) ; et un résultat d'un travail annulé ne
s'emploie pas (`core.md` amendement 86 point 2). (B) **Ne jamais annuler** : un travail `Normal` en file
derrière des créations de pipelines compilerait une demande périmée, puis la suivante attendrait de
nouveau en file ; et la promesse de l'annulation par ticket serait retirée (DEC-264). (C) **Une pose
par demande** : plusieurs compilations d'une même sortie en vol, l'ordre de leurs fins non promis
(`core.md` amendement 86 point 5 (b)) ; une forme plus ancienne pourrait arriver après une plus
récente. (D) **Partager les déclarations par un `Arc` copié à l'écriture** (`Arc<Vec<PassSet>>`, copie
au dépôt seulement si un travail les tient) : une copie de moins par pose, quelques microsecondes au
plus pour un graphe de quelques centaines de passes, quelques fois par session ; un type de plus à
toutes les écritures des contributions, pour un gain que rien ne mesure ; à reprendre si
`bench/graphe-rendu` montre la copie. (E) **Faire l'étape 12 dans le travail** (le `GraphCompiler`
prêté) : le graphe de l'ordonnanceur lit l'image, faite des objets de la carte, que seul le point de
service crée. (F) **Un indicateur « commencé » partagé par un atomique** entre le travail et le module :
interdit (`core.md` amendement 86 point 7 (b) : ce que le travail rend passe par sa fin seulement) ;
la porte de la case, tenue par l'hôte et non par le module (`core.md` amendement 100 point 1), le remplace. (G) **Un repli au
point de service** quand la réserve est pleine ou qu'il n'y a pas de worker de service : il rendrait
au lot de service la compilation que l'amendement 86 en retire. (H) **Une échéance pour tout
`module.background_busy`** : une pose tentée pour rien quand le module tient un travail en vol, dont la
fin appelle déjà `serve` ; l'échéance est gardée pour le seul cas où les cases sont prises par une vie
finie (point 6 (a)).

**Ce qui n'est pas sûr, et qui se tranche au lot ou à la mesure.** (1) Le défaut de 20 ms de
`render_graph.compile.retry_after_ms` n'est pas mesuré : aucun banc ne remplit la réserve. (2)
L'attente d'une compilation `Normal` derrière des créations de pipelines pendant un chargement se
mesure à `graphe-banc` ; si elle dépasse une image, la règle de priorité se revoit par amendement.
(3) Sans worker de service, l'écart de `ordonnanceur.md` amendement 39 point 6 reste ouvert.

Le statut et le bloc « Validation » ne changent pas.

