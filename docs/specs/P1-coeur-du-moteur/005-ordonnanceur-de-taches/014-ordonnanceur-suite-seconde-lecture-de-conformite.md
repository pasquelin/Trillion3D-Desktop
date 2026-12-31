# ordonnanceur — Réponses du mainteneur (2026-11-17) : ce qui a changé, et où (partie 2/2)
Index : [ordonnanceur.md](001-ordonnanceur-sommaire-et-validation.md)

**Seconde lecture de conformité (`0cd5196`).** Les neuf écarts majeurs de la première
lecture sont confirmés corrigés ; la correction en avait ouvert deux, corrigés ici. (A) Le
lot L0 ne déclare plus que les clés qu'il ajoute (`gdt-cpus`, `objc2`, `objc2-foundation`,
`atomic_refcell`) ; `loom`, `crossbeam-queue`, `sysctl` et `allocation-counter` viennent de
la section « Foundation » de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, aux mêmes versions, reprises par `workspace = true`
(§14, §10). (B) Le nœud S6 ne remplace que le graphe de pas ; le graphe de service est
installé par le conducteur au cycle où le lot de service rentre, avant le lot suivant de la
piste (§3.7, §3.12, §4, §12, accordé avec `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8).

5. **Une bibliothèque de tâches ou notre boucle** (**retirée des questions le 2026-11-19 : à trancher par la mesure, TM-8** ; ancien texte : DEC-102, critère « rapide »). Mesuré
   (partie D, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`, sous charge étrangère) : `rayon-core` avec `join` n'alloue rien et tient 79,8 %
   (D1) et 82,4 % (D2) d'efficacité à 8 threads ; ses allocations viennent de `scope` ; `chili` alloue de
   4,3 à 75,7 fois par frame. (a) **recommandé** : **attendre `bench/ordonnanceur`**, qui met notre boucle
   face à cette barre dans le même harnais, puis choisir la plus rapide au-delà du bruit (DEC-130) ;
   (b) prendre `rayon-core` (`join` seulement) dès maintenant, et écrire chez nous les bandes, les deux
   familles, l'arène prêtée et le sommeil sans verrou qui lui manquent (§10) ; (c) garder notre boucle
   sans attendre le banc. *Pour l'auteur d'un jeu* : rien ne change à ce qu'il écrit ; (a) donne la
   boucle la plus rapide mesurée, au prix d'une décision après les lots ; (b) prend une bibliothèque très
   employée, mais qui prend un verrou au réveil ; (c) décide sans chiffre.
6. **Un dossier d'`unsafe` pour la primitive de réveil** (**retirée des questions le 2026-11-19 : à trancher par la mesure, TM-5** ; ancien texte : DEC-083, DEC-086). Mesuré (partie B,
   machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : `park`/`unpark` coûte au réveilleur de 6,96 à 83,8 µs au p99, pour 5 µs. **Pistes sans
   `unsafe` à essayer d'abord** (DEC-083) : la remesure au calme (la charge étrangère peut expliquer la
   queue) ; un réveil plus rare (la politique en chaîne et la rotation bornée réduisent déjà les
   réveils) ; une attente sur adresse par une crate à interface sûre (`atomic-wait` 1.1.0, BSD-2-Clause,
   dans la liste blanche de `deny.toml`), mesurée contre `park` ; la variable de condition de la
   bibliothèque standard, pour mémoire (elle prend un verrou). (a) **recommandé** : **rien avant la
   remesure de la partie B au calme** ; puis, si le budget reste manqué, les pistes sans `unsafe` dans cet
   ordre ; un dossier seulement si aucune ne tient le budget ; (b) ouvrir tout de suite le dossier d'une
   attente du système appelée directement (crate-frontière). *Pour l'auteur d'un jeu* : un réveil plus
   lent retarde le départ d'un lot de quelques dizaines de microsecondes au pire, jamais ce qu'il
   calcule ; (b) le corrigerait peut-être plus tôt, au prix de code que le compilateur ne vérifie pas.
7. **La lecture de Q-S2, la classe du service** (**retirée des questions le 2026-11-19 : à trancher par la mesure, TM-1** ; ancien texte : DEC-103, DEC-130 ; corrigée le 2026-11-19).
   Mesuré (partie A, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`, sous
   charge étrangère) : médiane des médianes des 8 threads de frame, **seuls 502 516 127 it/s (écart
   interquartile 2 510)**, **avec 4 threads utilitaires 502 098 565 (écart interquartile 0)** ; écart
   417 562 it/s (0,083 %, environ quatre pas d'horloge d'une tranche de 200 µs), bruit 2 × 2 510 =
   5 020. La règle commune (`bench/shared/src/noise.rs`) lit l'écart **hors du bruit** ; son cas
   d'horloge ne s'applique pas, l'un des deux écarts interquartiles n'étant pas nul. La règle de ce
   design (§12, ligne A) donne donc **`idle`** (les threads d'arrière-plan avancent : au moins 2 564
   tranches par seconde). La lecture écrite ici auparavant (« l'écart interquartile vaut 0, le bruit
   n'est pas lisible, l'écart est dans le bruit ») ne prenait que l'écart interquartile du mélange ; elle
   est retirée. **La question se tranche sur la remesure au calme de cette nuit** (tranches de 2 000 µs
   pour A, 1 000 µs pour Aservice), dont la résolution est dix fois plus fine. (b) **recommandé** :
   **appliquer la règle commune**, donc **`idle`** sous macOS (le seul système mesuré ; `economy`
   ailleurs, conçu, non mesuré), à confirmer ou infirmer par la remesure, lue par la même règle ;
   (a) **garder le repli `economy`** malgré la règle : c'est un **écart à DEC-130 et à la règle de bruit
   commune**, que seul le mainteneur peut accorder, et qu'il faudrait écrire comme tel (un écart de
   0,083 % compté hors du bruit, mais jugé trop petit : DEC-130 n'admet pas de seuil relatif). *Pour
   l'auteur d'un jeu* : avec (b), la frame ne partage plus ses cœurs performance avec le service, mais
   le travail de fond (chargement, commandes, `prepare`) peut attendre longtemps quand la machine est
   occupée (Apple prévient qu'un thread en arrière-plan peut ne pas tourner du tout pendant
   longtemps) ; avec (a), le travail de fond garde sa vitesse, et la frame perd un peu de temps de cœur
   performance au service, au-delà du bruit.

**Troisième lecture de conformité (`798eae8`).** (A) confirmé. Trois trous sur le chemin du
graphe de service, fermés en §3.7, §3.8, §4 et §12. (B3) Une seule suite, en trois temps :
**compilé** hors de la frame sans le monde (`compile_graph` → `CompiledGraph`, chaque nœud
avec une place vide), **lié** dans le lot de service hors d'un pas (`CompiledGraph::bind`,
qui appelle `FrameTask::bind` et `ExclusiveTask::bind` avec un `&mut dyn Any` contenant la
`StorageBinding` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; S6 pour une piste qui tourne, S2 pour une piste qui naît ;
seul endroit où les parts se prennent), **installé** (`install_graph` ne prend qu'un
`BoundGraph`). La place vide ne coûte rien à l'exécution, qui ne voit jamais un graphe non
lié. (B1) Une commande qui crée une piste n'arrive à S2 qu'avec ses deux premiers graphes
compilés ; S2 les lie, le conducteur les installe avant le premier lot ; une piste n'existe
jamais sans ses graphes. (B2) Un changement du jeu de modules se fait en deux temps (graphes
compilés d'abord, puis S3, S6 et le conducteur au même point de service) ; un nœud dont la
cible a disparu a un plan nul et ne prend aucun accès — en P1, seulement pour les modules,
puisqu'un magasin ne disparaît pas d'un monde en marche (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `0da3e15`, §3.2). Tests :
`unbound_graph_cannot_be_installed`, `bind_refused_returns_graph`,
`service_graph_replaced_between_lots` (avec la naissance d'une piste),
`module_change_waits_for_graphs`, `stopped_module_node_plans_nothing`.

**Dernière lecture de conformité (`1773564`).** (1) La règle du plan nul vaut pour **tout**
nœud d'un module absent, nœuds de pas compris : une liaison ou une installation refusée à S6
après un arrêt par S3 laisse l'ancien graphe, dont les nœuds du module arrêté ne font rien
(§3.7). (2) Une seule forme pour l'indicateur : `ModulePresence`, créé par l'hôte des modules
à `declare`, posé par S3 seul, porté par `NodeSpec::presence`, lu par l'ordonnanceur avant le
plan, une lecture (§3.7, §4). (3) Les tests qui demandent S3, S6, le conducteur et l'hôte des
modules sont rattachés au lot L3 de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (déplacés depuis au lot `core-L6`, dans
`t3dd_module` : table « ce qui a changé » ci-dessus) ; ce design garde, avec des faux,
`absent_node_plans_nothing` et `refused_bind_keeps_absent_nodes_idle` (§12, §14).

**Point fermé (ouvert jusqu’au 2026-11-19) : le vidage d’un module au nœud S5.** Un nœud parallèle ne touche jamais
l'entrée d'une exécution (§3.8) ; or la valeur `RunningModule` dont `trim(&mut self)` a
besoin est dans l'entrée du lot de service (`ServiceBundle::served`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`). Ce design
ne permet donc pas, tel quel, qu'un nœud **parallèle** de S5 vide un module. Repli : le
vidage des modules se fait dans un **nœud exclusif**, qui a l'entrée en `&mut` et appelle
`trim` module après module ; le vidage des magasins reste parallèle, un nœud par magasin. **Fermé le
2026-11-19** : le repli est la forme retenue par les quatre designs (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
§3.7, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §5 et ce design, §3.7) ; aucun nœud par module.

**Ce qui n'a pas pu être vérifié.**

- L'effet réel des classes sur le placement, sous charge et à vide ; le coût d'un réveil ;
  la cession du processeur par `ArrayQueue` sous dispute : `prep-ordonnanceur` A, B, C.
- Les essais compilés hors du dépôt ne mesurent rien : ils établissent que chaque forme
  s'écrit en Rust sûr, que les refus du compilateur sont ceux attendus, que les fautes sont
  nommées et que l'entrée revient. Aucun chiffre de ce design n'en vient ; chaque critère
  renvoie au banc qui le mesurera.
- La règle de §3.3 n'est jouée que sur des topologies injectées : aucune machine à un cœur,
  à trois niveaux, à fils matériels, ni de 64 ou 128 cœurs n'a été essayée ; la lecture des
  quotas et masques (Linux), des capacités (Linux) et des groupes (Windows) est lue dans le
  source de `gdt-cpus` et la documentation de la bibliothèque standard, pas exécutée.
- La relecture de classe après passage à la priorité fixe n'a pas été essayée.
- S'abonner aux notifications de mode d'énergie et d'état thermique de macOS : aucune
  interface sûre trouvée ; la relecture au point de service la remplace (§3.15).
- Le guide d'optimisation CPU d'Apple pour Apple Silicon : accès réservé, non lu.
- L'effet du mode jeu de macOS : seulement des observations tierces (P7).
- L'enchaînement et la fin anticipée sont essayés (`chain-essai`) avec une file globale et un
  emplacement de suite, pas avec les files locales de §3.6 ni la plage coupée en deux ; la
  plage de nœuds à planifier (`task.inline_plans_max`) et l'ouverture et la fermeture d'un
  nœud (`FrameTask::finish`) ne sont pas essayées.
- Le mode basse consommation (E2, basculé par le mainteneur ; machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) ne change pas le nombre de
  cœurs ; il ralentit les cœurs performance d'environ 16,5 %, mais E2 tournait sur batterie : l'effet du mode n'est
  pas séparé de celui de la batterie, **E2 se remesure sur secteur** (commande 8, après la validation depuis DEC-223 ; TM-9, §3.25 point 9).

