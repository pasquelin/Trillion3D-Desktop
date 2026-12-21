# réseau — 3.22 à 3.28 : horloge réseau, réserve d'entrées, entrées en retard, prédiction et correction, copies distantes, corps, compensation de latence
Index : [réseau](010-reseau-sommaire-et-validation.md)

### 3.22 L'horloge réseau (EX-18, EX-41, NET-F10, Q-6)

**Une seule estimation**, `ClockSync`, par connexion, sur le fil réseau ; la prédiction, la réserve
d'entrées, la compensation de latence et le jeu la lisent (EX-18).

| Grandeur | Comment | Source |
|----------|---------|--------|
| aller-retour lissé et sa variation | à chaque acquittement d'un envoi daté au départ : `srtt` et `rttvar` comme le calcul de RFC 9002 §5.3 ; l'aller-retour du transport sert quand il existe (quinn le donne), la mesure applicative sinon (WebTransport de Chrome 158 n'a pas `getStats`, étude `009-…` §16.8) | RFC 9002 ; étude `009-…` |
| pas du serveur maintenant | pas lu dans le dernier datagramme d'état, plus la moitié de l'aller-retour lissé, en pas : le biais d'un demi-aller-retour d'Unreal (CL-9) est compensé | spec CL-9 |
| gigue | `rttvar`, et la dispersion des arrivées d'état autour de leur cadence attendue | — |
| avance cible du client | moitié de l'aller-retour + `net.input.reserve_target_steps` (2) + une marge de gigue (`net.clock.jitter_margin_sigma` × gigue), en pas | Riot, 2020-07-28 ; Overwatch (résumé Edgegap), étude `009-…` §16.3 |

**Le temps de jeu est le pas entier de P1** (Q-6) : le serveur avance à pas fixe (DEC-116) ; le client
date ses actions du pas qu'elles visent sur l'horloge du serveur (`target_tick`), en avance de l'avance
cible.

**Aucun message reçu ne commande l'avance du temps** : chaque piste suit sa propre horloge (P1) ; le
serveur n'envoie qu'un écart de réserve, que le client traduit en une durée de pas un peu plus longue
ou plus courte. Voie hors de US 12,145,066 (relais d'avance du temps, signalé par 027).

### 3.22.1 Le calcul de l'horloge réseau, pas à pas

`ClockSync` tient, par connexion, quatre valeurs, mises à jour sur le fil réseau à chaque
acquittement qui rend un envoi daté (le registre par paquet garde l'heure de départ) :

| Valeur | Mise à jour | Source |
|--------|-------------|--------|
| `latest_rtt` | heure d'arrivée de l'acquittement − heure de départ de l'envoi acquitté le plus récent | RFC 9002 §5.1 |
| `min_rtt` | plus petit `latest_rtt` vu sur `net.clock.min_rtt_window_s` (glissant) | RFC 9002 §5.2 (sur une fenêtre, ici réglable) |
| `smoothed_rtt`, `rttvar` | `rttvar = 3/4 × rttvar + 1/4 × |smoothed_rtt − latest_rtt|` ; `smoothed_rtt = 7/8 × smoothed_rtt + 1/8 × latest_rtt` | RFC 9002 §5.3 |
| pas du serveur estimé | pas lu dans le dernier datagramme d'état + `smoothed_rtt ÷ 2` converti en pas, plus les pas écoulés depuis son arrivée | §3.22 |

Le délai d'acquittement volontaire du client (au plus `net.ack.max_interval_ms`) est porté dans le
datagramme d'entrées et retranché, comme `ack_delay` dans QUIC (RFC 9002 §5.3). Le quart et le huitième
sont des constantes de la norme, pas des réglages du jeu. L'estimation se lit par `net.connection.get`
(`rtt_ms`, `rttvar_ms`, `server_tick_estimate`, `lead_steps`).

### 3.23 La réserve d'entrées du serveur (DEC-355 Q-8, Q-9 ; EX-42, EX-46)

**La réserve est la table des actions datées de P1** (`commandes.md` §3.16), rien de plus : les actions
d'un joueur y attendent leur pas. Ce design en règle la longueur par l'avance du client.

| Point | Choix | Source |
|-------|-------|--------|
| cible | `net.input.reserve_target_steps` = 2 pas d'avance au moment de l'application | DEC-355 ; Riot (deux pas de tampon serveur), étude `009-…` §16.6 |
| redondance | chaque datagramme d'entrées porte les 6 dernières actions (`net.input.redundancy`) | DEC-355 ; spec flux 5 point 4 |
| seuil qui monte | une famine (aucune action du joueur au pas appliqué alors qu'il en envoie) relève la cible de 1, jusqu'à `net.input.reserve_max_steps` (6) | DEC-355 ; spec flux 5 point 4 (valeur indicative, EX-46) |
| seuil qui redescend | après `net.input.reserve_calm_s` sans famine, la cible baisse de 1, jusqu'à la cible de départ | DEC-355 ; parité avec Unreal 5.8 (notes de version, étude `009-…` §16.2) |
| réglage de l'avance | le serveur met l'écart de réserve dans chaque datagramme d'état ; le client change `frame.time_scale` de sa piste (P1) d'au plus `net.clock.dilation_step_permille` par seconde, borné par `net.clock.dilation_max_permille` | DEC-355 (« dilatation du client ») ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15 |
| visible | la dilatation en cours est lue par `net.connection.get` et `net.status` ; une seule, pour toute la piste (NET-F22) | EX-41 |
| débordement | une action trop en avance est refusée par P1 (`play.too_early`, `command.play.max_lead_ms`), comptée | P1 |
| vide | aucune action synthétisée : l'**intention** du joueur (état prédit posé par ses commandes d'intention, T-JEU-11) garde sa valeur du pas précédent ; c'est la « dernière entrée répétée » de DEC-355, sans fabriquer d'action | DEC-355 ; `029-…/012-…` |

**La gigue ne règle que la réserve et l'horloge** : jamais une position ni une valeur de jeu (voie hors
de US 11,771,984).

**Joueur durablement en retard** (DEC-355 Q-9). Sa dilatation atteint la borne ; ses actions en retard
sont comptées ; au-delà de `net.input.late_quota_permille` d'actions en retard sur
`net.input.late_window_s`, la connexion est fermée avec la raison `late_quota` (événement, raison
lisible).

### 3.23.1 La réserve, sur une frise (exemple de la règle, pas une mesure)

120 pas par seconde, 60 envois d'entrées, cible 2 pas.

| Temps | Ce qui arrive | Réserve au serveur | Ce que fait le client |
|-------|---------------|--------------------|-----------------------|
| 0 s | régime : chaque action arrive 2 pas avant son pas | 2 | rien |
| 3,0 s | une rafale de gigue : trois actions arrivent après leur pas | 0 puis famine | le serveur jette et compte les trois ; l'intention précédente reste ; la cible monte à 3 |
| 3,1 s | l'écart de réserve (−3) part dans chaque datagramme d'état | — | dilatation : la piste allonge ses pas de 10 ‰ par seconde, jusqu'à la borne de 50 ‰ |
| 3,5 s | l'avance du client a gagné un pas | 3 | la dilatation revient à zéro |
| 8,5 s | `net.input.reserve_calm_s` (5 s) sans famine | 3 → 2 | la piste raccourcit ses pas, l'avance perd un pas |
| plus tard | un client qui reste au-delà de `net.input.late_quota_permille` d'actions en retard sur `late_window_s` | — | fermeture `late_quota`, raison lisible |

Unreal monte le seuil à chaque famine et, dans la version lue, ne le redescend pas (CL-27) ; ses
notes de 5.8 annoncent une dilatation qui réduit la file (étude `009-…` §16.2) : notre seuil qui
redescend est donc la parité ; le gain vient de la cadence (120 pas, 60 envois), pas de la régulation
(étude `009-…` §16.6).

### 3.24 Une entrée en retard (US 10,773,168)

Une action qui arrive après son pas visé, chez le serveur, est **jetée et comptée** : `command.play.late_policy`
vaut `drop` pour l'origine `network` (P1 réserve cette valeur à P9, partie 011 §2.6). Le serveur ne
réécrit jamais un pas passé de son monde : la prédiction du client se corrige par l'état reçu. Le
datagramme suivant porte la même action (redondance) : une perte isolée ne se voit pas ; seul un retard
plus long que la réserve fait perdre une action. Ce qui est perdu se lit (`net.connection.get`,
`late_dropped`).

**Entrées datées sous le pas.** Le champ `sub_step` de l'estampille (16 bits, réservé par P1) reçoit la
fraction du pas où l'entrée a été lue chez le client (CS2, Valve, 2023-03-22, étude `009-…` §16.6). Il
ordonne deux actions d'un même pas et sert au jeu qui le lit (un tir) ; gain théorique d'une
demi-période de pas, 4,2 ms à 120 Hz (calcul de l'étude, à mesurer).

### 3.25 Prédiction et correction (EX-1, EX-16, EX-40, EX-45, Q-7, Q-30)

**Le modèle est celui de P1** (DEC-136) : la piste du client est `predicting`, portée `marked`, monde en
`ecs.authority.check = remote`. Les entités que le client prédit portent `Predicted` : son personnage,
ce qu'il tient, les corps de ses îlots (§3.27), et les copies distantes d'un type en mode `predict`
(§3.26). Ce design pose et retire le bit, compare, déclenche, lisse.

**Comparer** (au nœud 1, étape (e), à l'application d'un lot reçu daté du pas N) :

1. Pour chaque entité prédite du lot, la valeur reçue se compare à la valeur que le client avait au
   pas N, lue par la vue « au pas k » du monde (DEC-345) — jamais à l'état courant.
2. La comparaison se fait champ par champ, en valeurs quantifiées au palier `near` (§3.17) ; le seuil
   d'un champ est `net.predict.tolerance.<champ>` (en unités du champ : mètres, radians), 0 par défaut
   pour un champ entier ; les corps prennent les seuils de P5 (`physics.resim.*`).
3. Si rien ne dépasse : rien n'est fait ; l'entité est « confirmée » au pas N (état `confirmed` de
   l'enveloppe de ses actions, P1).

**Corriger** :

- Hors des corps, une entité qui dépasse demande une **rafale** depuis N (P1 `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) : le
  premier pas rejoué écrit l'état reçu des entités en écart, puis les systèmes `predicted` rejouent les
  actions du `PlayLog` jusqu'au pas courant ; le `TrackHook` de ce design la lance au lot suivant.
- Les corps passent par `choose_replayed_islands` (P5) : seuls les îlots touchés rejouent (DEC-330),
  ce qui borne le coût à k îlots sur n.
- Une rafale plus chère que son budget (`frame.resim.budget_permille`, `physics.resim.budget_permille`)
  est étalée (P1), ou l'état reçu est écrit au pas courant comme une écriture datée (P5) : la partie
  reste juste, l'écart se lisse.
- Un pas N plus vieux que la fenêtre de retour : `RollbackTooOld`, l'état reçu s'impose au pas
  courant et se compte.

**Lisser** : l'état simulé est corrigé tout de suite ; l'**état affiché** rejoint par le décalage de
correction que la publication de P1 résorbe en `frame.late.blend_ticks` (P1 §3.15, « Ce qui n'est pas
ici »). Un écart plus grand que `net.predict.snap_distance_m` saute (téléportation publiée, P1), et se
compte comme recalage (EX-40 : aucun recalage silencieux).

**Mesurer** (EX-45) : `net.prediction.status` rend, par fenêtre : corrections, ampleur moyenne et
maximale, îlots et entités rejoués, pas rejoués, µs de rafale, étalements, recalages.

**Empreintes** (DEC-358 Q-30) : jamais envoyées aux clients livrés. Le serveur, les bots et les tests
comparent les empreintes par composant de P1 (`world.get_fingerprint`), pour trouver une
désynchronisation ; un client corrige par les écarts d'état (voie hors de US 12,814,403).

**Effets rejoués** : une rafale ne rejoue aucun son ni effet déjà joué (registre de P1, clés stables) ;
un effet prédit qui disparaît après correction s'éteint en fondu (P1).

### 3.25.1 Une correction, pas à pas (exemple de la règle)

Un client à 120 pas par seconde est au pas 2 000. Il reçoit un lot daté du pas 1 994.

1. Au nœud 1 du pas 2 001, étape (e), le lecteur applique le lot : structure d'abord (une grenade
   née au pas 1 993, identité `dynamic` confirmée : elle remplace l'identité provisoire que la
   prédiction avait posée, par la clé `(pas, rang)`) ; valeurs des copies distantes interpolées.
2. Pour les entités prédites du lot (son personnage, la grenade), la valeur reçue se compare à la
   valeur du pas 1 994, lue par la vue « au pas k ». Personnage : 0 écart. Grenade : 4 cm sur la
   position, au-dessus du pas `near` de 1 mm.
3. Le `TrackHook` lance au lot suivant une rafale depuis 1 994 : le premier pas rejoué écrit la
   position reçue de la grenade ; les systèmes `predicted` rejouent les actions du `PlayLog` sur
   7 pas, pour les seules entités `Predicted` (portée `marked`).
4. La grenade est un corps : `choose_replayed_islands` (P5) rend son îlot (elle seule, en l'air) ;
   aucun autre corps ne rejoue.
5. La publication du dernier pas rejoué porte, pour la grenade, un décalage de 4 cm moins ce que la
   rafale a rattrapé ; la sortie le résorbe en `frame.late.blend_ticks`.
6. Coût : 7 pas × 1 entité ; `net.prediction.status` compte une correction de 4 cm.

Le même cas chez Unreal rejoue tous les objets prédits sur 7 pas (NET-F25).

### 3.26 Les copies distantes (EX-17)

Une **copie distante** est une entité que le client ne prédit pas : un autre joueur, un PNJ loin, un
objet. Son mode d'affichage est **explicite**, par type (`net.remote.mode.<type>`) et pour le projet
(`net.remote.mode_default`) ; aucune extrapolation ni anticipation ne se fait en silence.

| Mode | Ce que voit le client | Coût | Quand |
|------|-----------------------|------|-------|
| `interpolate` (**défaut**) | l'état entre deux états reçus, affiché `net.remote.delay` derrière l'horloge du serveur estimée | trois états gardés par entité ; aucune rafale | défaut : mouvement fluide, aucune correction visible |
| `latest` | le dernier état reçu, écrit à son arrivée | rien | objets qui changent rarement (portes, états de jeu) |
| `predict` | l'entité porte `Predicted` : elle avance au présent du client avec la dernière action connue de son propriétaire, et se corrige par rafale | rafales en plus, par îlot ou par entité | ce que le jeu choisit (un ballon partagé, un véhicule tamponné) ; c'est le défaut d'Unreal (spec flux 5 point 3), ici un choix |

**Le retard d'interpolation.** `net.remote.delay` vaut `auto` : 1,5 intervalle d'envoi plus la marge de
gigue (Gaffer, 2015-01-04 : 1,5 intervalle en pratique, 2,5 à 3,5 contre une ou deux pertes de suite ;
étude `009-…` §16.6). À 60 envois par seconde : 25 ms plus la marge, contre 50 ms à 30 envois. Un état
manquant prolonge le dernier mouvement d'au plus `net.remote.hold_ms`, puis fige : jamais une
extrapolation longue.

**Où l'interpolation se fait.** Le lecteur garde les trois derniers états reçus d'une copie
`interpolate` ; à chaque pas, au nœud 1 étape (e), il écrit dans le monde la valeur interpolée au
temps « serveur estimé moins `delay` », par le lot `Replica` ; la publication et l'interpolation entre
pas de P1 font le reste. Les systèmes du client lisent donc l'état affiché des copies : c'est ce que le
joueur voit, et ce que vise un tir (la compensation de latence du serveur part de ce même temps,
§3.28).

**Pourquoi `interpolate` par défaut** (EX-17 : « justifié par une mesure ») : le banc
`prep-reseau-copies-distantes` compare les trois modes sur 10 à 1 000 copies, RTT de 0 à 200 ms, pertes
de 0 à 10 % : latence perçue (écart entre l'état affiché et l'état vrai du serveur au même instant),
µs de client par pas, corrections visibles par seconde. Le défaut reste `interpolate` sauf si `predict`
gagne sur les trois au-delà du bruit (DEC-103) ; Roblox rend la prédiction des autres joueurs
optionnelle (forum, 2026-05-08, étude `007-…` §2.1).

### 3.26.1 Une copie distante interpolée (exemple de la règle)

60 envois par seconde (intervalle 16,7 ms), gigue mesurée 4 ms, marge de deux écarts-types : le délai
`auto` vaut 1,5 × 16,7 + 2 × 4 = 33 ms. À chaque pas, le lecteur prend les deux états reçus qui
encadrent le temps « serveur estimé − 33 ms » et écrit la valeur interpolée (position linéaire,
rotation par interpolation sphérique de `t3dd_math`). Un état perdu : les deux états qui l'encadrent
suffisent tant que l'écart reste sous `delay` ; au-delà, le dernier mouvement est prolongé
`net.remote.hold_ms` puis figé, et compté.

### 3.26.2 Ce que coûte chaque choix chez le client (exemple de la règle, à mesurer)

| Choix | Mémoire | Calcul par pas | Calcul par correction |
|-------|---------|----------------|-----------------------|
| copie `latest` | rien de plus que la ligne du monde | une écriture à l'arrivée | — |
| copie `interpolate` | trois états quantifiés par entité (≈ 3 × 32 octets) | une interpolation par entité visible | — |
| copie `predict` | photo de P1 des types prédits de l'entité, sur la fenêtre | systèmes `predicted` sur l'entité | rafale : entités prédites × pas rejoués |
| corps `interpolate` | trois états | une interpolation | — |
| corps `soft_correct` | rien de plus | simulation locale | une écriture datée |
| corps `island_replay` | photo de P1 et `SolverState` de P5 (≈ 170 Kio par pas pour 1 000 corps actifs, 027 §3.12.7) | simulation locale | rafale de l'îlot |

Ordre de grandeur : 1 000 copies `interpolate` coûtent ≈ 96 Kio et une interpolation par copie et par
pas ; les mêmes en `predict` coûteraient la photo et une rafale par correction, ce que
`prep-reseau-copies-distantes` chiffre.

### 3.27 Les corps physiques : quatre modes, un par îlot (DEC-355 Q-23 ; EX-38, EX-39, EX-40)

**L'état d'un corps est un composant comme un autre** (EX-38) : `Placement`, `BodyMotion`, `BodyAwake`
de P5 sont `predicted` et `replicated` ; ils voyagent par le même écrivain, à la cadence et au palier de
leur entité ; l'en-tête du datagramme porte le pas du serveur. Aucun canal à part.

| Mode (`BodyNetMode`) | Chez le client | Correction |
|----------------------|----------------|------------|
| `none` | le corps n'est pas répliqué : il vit en local (un débris de décor) | aucune |
| `interpolate` | le corps est cinématique chez le client et suit les états reçus comme une copie `interpolate` (§3.26) | aucune : il est toujours l'état du serveur, en retard du délai |
| `soft_correct` | le corps est simulé en local sans `Predicted` ; un état reçu au pas N est avancé au pas courant (position + vitesse × écart de pas) et **écrit au pas courant par une action datée de correction** (DEC-330 : déplacement d'un corps seulement par téléportation, correction réseau ou outil) ; l'écart affiché se lisse | sans rafale ; coût d'une écriture |
| `island_replay` | le corps porte `Predicted` ; il est prédit et se corrige par le rejeu de son îlot (P5 §3.12.4) | rafale par îlot |

**Défaut** : `net.body.mode_default` = `island_replay` pour les corps qui touchent un îlot du joueur
local à moins de `net.body.predict_radius_m`, `interpolate` pour les autres corps répliqués (DEC-296 :
la prédiction physique est active dans les modules réseau ; 027 §3.12.5 : les corps loin qui ne sont pas
prédits suivent l'état reçu, « décision de P9 »).

**Un seul mode par îlot** (DEC-355, EX-39). À chaque pas, le mode effectif d'un îlot est le plus fort de
ses corps, dans l'ordre `island_replay` > `soft_correct` > `interpolate` ; un corps qui entre dans un
îlot d'un mode plus fort y est **promu** à partir du pas suivant (son bit `Predicted` posé : son
historique commence là ; avant, il est « suivi » au sens de P5 §3.12.4, avec sa pose enregistrée). La
promotion est comptée et dite (`net.body_mode_promoted`, `net.body.mode.get` rend le mode demandé et le
mode effectif). Le moteur dit donc toujours quand deux corps qui interagissent n'avaient pas le même
mode.

**Aucun recalage brutal silencieux** (EX-40) : chaque recalage (écart au-delà de
`net.predict.snap_distance_m`, rafale trop chère écrite au pas courant) est compté, daté, mesuré
(`net.prediction.status`) ; les seuils sont en mètres et en radians, ceux de P5.

**Synchronisation des pas** (EX-41) : la physique suit le pas de la piste (P5) ; il n'y a qu'une horloge
et qu'une dilatation, celles de §3.22 et §3.23 (NET-F22).

### 3.28 La compensation de latence du serveur (étude `002-…` §3.4 ; US 12,373,615)

**Le besoin** : valider un tir dans l'état que voyait le tireur, sans rembobiner le monde.

**Comment, sans rembobiner.** Une commande de tir porte son pas visé, son `sub_step` et le temps
d'affichage des copies chez le tireur (pas serveur estimé moins `net.remote.delay`, porté par
l'estampille). Le serveur lance **une requête en lecture seule** sur l'état de cet instant :
`QueryGate::run_at_step(k)` de la physique (`027-physique/013-…` §3.8.12) : candidats par une requête de
bornes autour du tir, poses du pas k lues par la vue « au pas k » du monde (DEC-345) pour ces seuls
candidats, test fin de la bibliothèque à ces poses, tri canonique. Aucun second historique, aucun
arbre temporaire, aucune pose remise dans le monde.

Aucun état n'est rembobiné : les candidats servent seulement à lire des poses passées, et l'entrée
s'applique au monde présent (voie hors de US 12,373,615, revendication 1 : volume calculé, entités de
ce volume **rembobinées**, entrée appliquée). L'élargissement des candidats autour du tir est relu par
le conseil en brevets avant le lot `reseau-compensation-de-latence`.

**Fenêtre bornée.** `net.lagcomp.window_ms` (200 ms par défaut ; ordre de grandeur de Valve cité de
mémoire par l'étude `002-…` §3.4, à mesurer ; Riot écrit une limite, étude `009-…` §16.6) : un tir plus
vieux est validé contre l'état présent, et compté. Sans limite, un joueur à 500 ms toucherait un
adversaire à couvert (Riot, 2020-07-28).

**Le jeu choisit** : `net.lagcomp.enable` par commande de tir (déclarée), éteint pour le reste. La
commande `net.lagcomp.check` rejoue une validation pour l'enquête, sans effet.

### Ce qui se publie (3.22 à 3.28)

`net.prediction.status` et `bench/latence` publient, par fenêtre et par connexion : corrections par
seconde, ampleur médiane et maximale, pas rejoués, µs de rafale, entités et îlots rejoués, recalages,
actions en retard jetées, dilatation moyenne et maximale, avance du client en pas, délai d'interpolation
en vigueur. Chaque chiffre publié porte la machine, la commande et le commit (règle du dépôt).

### Tests de cette partie (3.22 à 3.28)

| Test | Ce qu'il prouve |
|------|-----------------|
| `clock_offset_unbiased_under_symmetric_delay` | le pas du serveur estimé n'a pas le biais d'un demi-aller-retour (CL-9) |
| `reserve_rises_on_starvation_and_falls_when_calm` | la cible monte à la famine, redescend après le calme, reste bornée |
| `late_input_dropped_never_rewrites_past` | une action en retard est jetée et comptée ; aucun pas passé du serveur n'est rejoué |
| `missing_input_keeps_previous_intention` | sans action, l'intention du pas précédent reste ; aucune action n'est fabriquée |
| `dilation_bounded_and_reported` | la dilatation ne dépasse jamais sa borne et se lit |
| `jitter_never_moves_a_position` | la gigue change la réserve et l'horloge, jamais une valeur de jeu |
| `prediction_compares_at_step_n` | la comparaison lit l'état du pas N, jamais l'état courant |
| `correction_replays_only_touched_island` | un corps en écart ne fait rejouer que son îlot |
| `correction_is_smoothed_not_snapped` | sous `snap_distance_m`, l'affiché rejoint en fondu ; au-delà, un recalage compté |
| `remote_copy_mode_is_explicit` | aucune copie n'est extrapolée ni prédite sans le mode `predict` |
| `island_has_one_mode` | un îlot n'a qu'un mode effectif ; une promotion est comptée et dite |
| `soft_correct_writes_dated_correction` | un corps `soft_correct` n'est déplacé que par une action datée de correction (DEC-330) |
| `lag_switch_window_bounded` | un tir plus vieux que `net.lagcomp.window_ms` est validé contre le présent |
| `lagcomp_rewinds_nothing` | la validation d'un tir ne change aucun état du monde |
| `no_fingerprint_sent_to_shipped_client` | aucun message vers un client livré ne porte d'empreinte d'état |
