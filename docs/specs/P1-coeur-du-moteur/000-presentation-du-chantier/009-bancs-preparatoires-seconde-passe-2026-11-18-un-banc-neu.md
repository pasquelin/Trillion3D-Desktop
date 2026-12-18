# Demande de bancs préparatoires — design `core.md` (P1) — partie 2/2
Index : [core.md](007-bancs-preparatoires-core.md)

## Seconde passe (2026-11-18) : un banc neuf et trois compléments

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md` §1.8), sur `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13, §3.14, §6.7, §10 et §12
(« Tests et mesures de la seconde passe ») et sur l'étude `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md`
§12. **Rien de ce qui précède ne change** : les parties déjà mesurées gardent leurs règles et leurs
verdicts. Aucun chiffre ci-dessous n'est une mesure. Là où le design ne dit pas assez pour écrire
une règle chiffrée, la fiche le dit comme **question ouverte** et donne une lecture proposée, que
l'architecte de `core.md` confirme ou corrige avant la mesure.

### Contraintes communes de la seconde passe

Elles valent pour les bancs neufs et les compléments de **tous** les fichiers de ce dossier ; les
autres fiches y renvoient.

- **Celles de « Contraintes communes » ci-dessus**, avec Rust 1.100.0 (DEC-118), profil `release`
  du workspace, `apple-m2`, aucun `unsafe` dans le code du banc, aucune logique du moteur, aucun nom
  de l'app de référence. Quand une candidate n'offre pas la boucle telle quelle, le banc écrit la boucle de
  référence la plus courte (`reference_*`), d'après une formule publique ou une phrase du design,
  jamais le code d'une crate du moteur.
- **Machine au repos demandée** (`P1-lots.md` §1.8) : la commande attend une machine calme avec les
  réglages par défaut de `bench/shared` ; si elle ne se calme pas, c'est l'agent qui conduit le
  chantier qui décide de lancer avec la levée du refus (DEC-103), et le résultat le dit
  (`machine_at_rest`, charge avant et après).
- **Un seul banc à la fois** ; aucun agent ne compile, aucun commit n'entre dans l'arbre mesuré
  pendant la mesure (DEC-124) ; l'app de référence n'est pas lancé (DEC-068).
- **Bruit et lecture** : un écart ne se lit que s'il dépasse deux fois le plus grand écart
  interquartile des deux séries (DEC-103) ; l'option plus rapide au-delà du bruit est prise, quelle
  que soit la taille du gain ; dans le bruit, l'option en place reste et se remesure ; quand chacune
  gagne sur un point différent, on cherche à combiner avant de choisir (DEC-130). Les budgets
  absolus du design restent.
- **Rien ne suppose la machine (DEC-148)** : nombre de processeurs logiques et de niveaux de cœurs,
  taille des caches, taille de page et mémoire physique sont **lus** au départ et écrits dans le
  résultat. Un paramètre qui en dépend se dit en fraction ou en rapport de ce qui est lu (« le
  nombre de cœurs du niveau le plus rapide », « la moitié des processeurs logiques ») ; une valeur
  fixe venue d'un design est gardée telle quelle et nommée comme valeur du design.
- **Conçu, non mesurable ici** : chaque fiche le dit. Une partie qui ne demande qu'une autre machine
  (Windows, Linux, x86-64, téléphone, plus de 12 processeurs logiques, plusieurs domaines de cache)
  s'écrit quand même dans le banc ; elle ne produit aucun chiffre ici et ne se présente jamais comme
  mesurée (DEC-142, DEC-148).
- **Rien ne traîne (DEC-131)** : les sorties brutes vont dans `bench/resultats/brut/` et s'effacent
  dès que le résultat est versé ; les fichiers générés (jeux de données, dépôts git d'essai,
  relevés de `footprint`, code machine émis) vivent dans un dossier temporaire du banc, effacé à la
  fin de la commande, même en cas d'échec ; le dossier de build du banc (`target/`) s'efface après
  la mesure versée ; aucun essai à blanc ne reste. Un complément écrit un fichier à part : le premier
  résultat reste tel quel (comme le second tour de `prep-ecs`).
- **Relecture complète (DEC-078) et conformité avant la mesure** ; un banc corrigé par elles se
  relance et ses chiffres remplacent les premiers.

### Banc neuf — `bench/prep-temps-rationnel/`

| | |
|---|---|
| **Demandé par** | `core.md` §3.13 et §12 (DEC-181) ; lu aussi par `frame.md` §3.16, point 1 ; étude `etude-usages-hors-jeu.md` §12, B1 |
| **Informe** | `core-L1` (`Rate`, `RationalTime`, `Timecode`), qui ne l'attend plus (DEC-223) : il code les défauts des points C-M1 et C-M2 de `core.md` §13, revus par amendement après la mesure ; `frame-L1` le lit (`rational_rate_never_drifts`) |
| **Sortie** | `bench/resultats/P1/prep-temps-rationnel.json` |

**Question tranchée.** La cadence rationnelle (`num / den`, instant de l'image `k` égal à
`⌊k × 10⁹ × den / num⌋` nanosecondes, calculé en entiers de 128 bits) coûte-t-elle plus, par pas, que
la formule entière qu'avaient les designs (`⌊k × 10⁹ / cadence⌋`) ? Garde-t-elle zéro dérive sur une
journée ? Le code temporel à images sautées fait-il l'aller-retour exact sur 10⁶ valeurs ?

**Ce qui est mesuré.** Trois parties, chacune sa commande ; toutes sur un thread.

| Partie | Formes et paramètres | Mesures |
|--------|----------------------|---------|
| T1 — coût par pas | `reference_integer` : `⌊k × 10⁹ / cadence⌋` en 64 bits ; `reference_rational` : `⌊k × 10⁹ × den / num⌋` en 128 bits ; `reference_rational_den1` : la même, avec une branche qui prend la formule entière quand `den = 1` (**le défaut du design** depuis la préparation de la validation, point C-M1 de `core.md` §13) ; et l'inverse de chacune, l'image qui contient un instant : **l'inverse corrigé** de `core.md` §3.13, `⌊((ns + 1) × num − 1) / (10⁹ × den)⌋`, la dernière image qui commence au plus à `ns` (l'ancienne forme, `⌊ns × num / (10⁹ × den)⌋`, est fausse quand la période n'est pas un nombre entier de nanosecondes : le banc écrit l'a montré par T2, de 1 381 020 à 6 912 000 images perdues ou doublées par jour, de `24000/1001` à `120`). Cadences : `60`, `120` (défaut, DEC-116), `1000` (borne haute de `frame.sim.rate_hz`), `24000/1001`, `30000/1001`, `60000/1001`. Indices : consécutifs depuis un `k₀` (ce que fait un conducteur), proches de la fin d'une journée, et la famille `past_64_bits` (depuis le premier indice où `k × 10⁹ × den` dépasse 2⁶⁴), que le banc ajoute. **À ajouter au banc** (point C-M2 de `core.md` §13) : dans `past_64_bits`, la **forme décomposée**, `k = q × num + r`, instant = `q × 10⁹ × den + ⌊r × 10⁹ × den / num⌋`, et son inverse (`ns + 1 = q × D + r` avec `D = 10⁹ × den` : `q × num − 1` si `r = 0`, sinon `q × num + ⌊(r × num − 1) / D⌋`), là où `num × 10⁹ × den` tient en 64 bits ; son accord avec la forme de 128 bits est vérifié avant tout chronométrage, comme pour les autres formes. `num` et `den` passent par `std::hint::black_box` : dans le moteur, ce sont des réglages lus en marche, jamais des constantes que le compilateur plie | ns par appel, médiane et écart interquartile, sur au moins 10 échantillons de 10⁶ appels après échauffement |
| T2 — dérive sur 24 h | cadences `24000/1001`, `30000/1001`, `60000/1001`, `120` ; tous les indices d'une journée et la première image du jour suivant. Contrôle indépendant de l'arrondi : `instant × num ≤ k × 10⁹ × den < (instant + 1) × num`, en 128 bits. Témoins, pour chiffrer ce qu'on évite : somme de périodes en `f64`, somme de périodes arrondies à la nanoseconde, produit `k / cadence` en `f64`, et la cadence `30` jouée contre `30000/1001` (le calcul de l'étude : environ 108 images par heure) | pour la forme rationnelle : images perdues ou doublées (`index_at(instant(k)) = k` et `index_at(instant(k + 1) − 1) = k`), écart maximal à la fraction exacte, en ns ; pour chaque témoin : dérive en images et en ns à 1 h et à 24 h |
| T3 — code temporel | `reference_timecode` : la règle publique des images sautées (numéros 0 et 1 sautés au début de chaque minute qui n'est pas un multiple de dix à `30000/1001`, 0 à 3 à `60000/1001`) ; 10⁶ numéros d'image par format, avec et sans images sautées : consécutifs depuis 0, tirés au hasard sur une journée (graine écrite), et autour de chaque changement de minute ; codes de numéros sautés ; passage de 24 h ; au moins dix valeurs publiques de référence, citées avec leur source à l'écriture du banc | allers-retours image → code → image faux (attendu : 0) ; codes sautés refusés (attendu : tous) ; jours rendus à part au-delà de 24 h ; ns par conversion, dans chaque sens |

**Règle de décision, écrite avant la mesure** (`core.md` §12) :

1. La cadence rationnelle **reste** : c'est décidé (DEC-181), le banc ne la remet pas en cause.
2. Coût (point C-M1 de `core.md` §13 ; **réécrite à la préparation de la validation**, DEC-223,
   DEC-103, DEC-130) : le défaut est la branche `den = 1` (`core-L1` l'écrit). À chaque cadence
   entière, `reference_rational` (avec `den = 1`) face à `reference_integer` : la branche ne part
   que si la formule unique de 128 bits est **plus rapide au-delà du bruit** à chaque cadence
   entière ; dans le bruit, ou plus lente, la branche reste (dans le bruit, elle se remesure). Le
   banc dit aussi si `reference_rational_den1` est dans le bruit de `reference_integer` (sinon, la
   question revient à l'architecte avec les chiffres). *Était* : « dans le bruit, une seule
   formule », qui retirait le défaut sur un écart illisible, contre DEC-103.
3. Dérive : la forme rationnelle doit donner **0** image perdue ou doublée et **0** ns d'écart à la
   fraction exacte sur 24 h, aux quatre cadences. Code temporel : **0** aller-retour faux, tous les
   codes sautés refusés. Un seul écart est un défaut de la formule du design, revu par l'architecte ;
   rien ne se règle dans le banc pour qu'il passe. Ce point a déjà joué : l'ancien inverse est
   corrigé dans `core.md` §3.13 ; le banc compte désormais les images perdues ou doublées avec
   **l'inverse corrigé** (à reprendre dans son code, `timed/src/drift.rs` et `forms.rs`).
4. Publiés sans règle : le coût à `den = 1001`, celui de l'inverse et du code temporel, la dérive
   des témoins.
5. Au-delà de 64 bits (point C-M2 de `core.md` §13, ajouté à la préparation de la validation) : dans
   la famille `past_64_bits`, la forme décomposée face à `reference_rational` (chemin long), à
   chaque cadence où elle s'applique ; elle prend le chemin long, et lui seul, si elle est plus
   rapide au-delà du bruit à chacune ; dans le bruit, la formule unique de 128 bits reste.

**Conçu, non mesurable ici.** Le coût sur x86-64 (la division de 128 bits y passe aussi par une
fonction de la bibliothèque du compilateur, d'un autre coût) et sur wasm32 (P8b) ; les cœurs plus
lents d'un téléphone. L'exactitude, elle, ne dépend d'aucune machine : elle est aussi tenue par les
tests de `core-L1` sur la CI des trois systèmes (`rate_instants_exact_over_a_day`,
`timecode_drop_frame_roundtrip`).

**Sorties et nettoyage.** Le JSON seul (machine, commande, commit, cadences, nombre d'indices,
métriques) ; aucune liste d'instants n'est gardée.

### Complément B1 de `prep-memoire` — mimalloc récent (DEC-154)

| | |
|---|---|
| **Demandé par** | `core.md` §6.7 (« mimalloc à la dernière 3.x publiée ») et §12 |
| **Informe** | `core-L0` (la version de la crate `mimalloc` prise dans `[workspace.dependencies]`) |
| **Sortie** | dans le fichier à part du second lancement de `prep-memoire` (nom proposé : `bench/resultats/P1/prep-memoire-tour2.json`), `prep-memoire.json` restant tel quel |

**Question tranchée.** La version de la crate `mimalloc` qui embarque la plus récente 3.x (au moins
3.4.1 d'après l'étude, qui corrige les nœuds mémoire et les blocs de plus de 4 Gio) est-elle aussi
rapide que 3.3.2 (`mimalloc` 0.1.52) et rend-elle la mémoire aussi bien ?

**Candidates.** `mimalloc` 0.1.52 (3.3.2) ; la version de la crate qui embarque la dernière 3.x,
relevée sur crates.io à l'écriture du banc, avec la version de `libmimalloc-sys` et de la
bibliothèque C embarquée, écrites dans le résultat ; licences refaites par `cargo deny`. Deux
binaires de banc à part (un processus n'a qu'un allocateur global, et deux versions 0.1.x de la même
crate s'unifient). **S'il n'existe pas encore de crate qui embarque une 3.x plus récente, le
complément est « sans objet »**, le résultat le dit, et `core-L0` garde 3.3.2 (le design le prévoit).

**Charges.** A1, A2, A3 et A5 de la partie A, mêmes paramètres, aux nombres de threads de la partie
A (pour se lire avec elle ; sur une autre machine : 1, la moitié et la totalité du niveau de cœurs le
plus rapide, et tous les processeurs logiques, lus). **Lancé dans la même session que le complément
1** (qui compare déjà mimalloc 3 et 2 sur A1 et A2, machine au calme) : un troisième binaire, la
même fenêtre calme.

**Règle de décision, écrite avant la mesure** (`core.md` §6.7, §12) : pour chaque cas de A1 (taille,
ordre de libération, threads), de A2 (1→1, 4→4), de A3 (tailles et alternance) et pour la mémoire
rendue de A5 (à 1 s et à 5 s, médiane des 10 processus), le rapport « dernière 3.x sur 3.3.2 » est
publié avec son verdict de bruit. **Une perte au-delà du bruit, sur un seul cas, revient au
mainteneur**, chiffres à l'appui, et `core-L0` attend sa réponse ; sans aucune perte lisible,
`core-L0` prend la dernière 3.x. Les gains sont publiés ; la moyenne géométrique des rapports, à la
façon du complément 1, est publiée pour information, sans décider.

**Conçu, non mesurable ici.** Ce que la nouvelle version corrige justement : plusieurs nœuds
mémoire et la machine qui les porte ; les blocs de plus de 4 Gio n'y sont pas une charge du banc.

### Complément B3 de `prep-memoire` — gros blocs rendus au système (T-CPU-9)

| | |
|---|---|
| **Demandé par** | `core.md` §6.7 (« Les gros blocs d'octets rendus au système, sans `unsafe` »), §10, §12 ; réglage `memory.block.direct_min_bytes` (`to_measure: B3`) |
| **Informe** | `core-L3` (`DirectBuffer<T: Pod>` sur `memmap2`, ou un `Vec` dessous) ; le défaut de `memory.block.direct_min_bytes` |
| **Sortie** | le fichier du second lancement de `prep-memoire` (ci-dessus) |

**Question tranchée.** Un gros tampon de types simples pris directement au système par une mémoire
anonyme de `memmap2` (`MmapMut::map_anon`, sûre) et vu par `bytemuck` (sûr pour un type `Pod`)
rend-il sa mémoire au système à sa destruction, et à quel coût face au même tampon pris à
l'allocateur courant ?

**Candidates.** `memmap2` 0.9.12 (`map_anon`, puis destruction) et `bytemuck` (la version que tire
déjà `wide`, `derive`), licences refaites par `cargo deny` ; témoin : un `Vec<u8>` de la même taille
sur mimalloc 3 (l'allocateur du moteur : 3.3.2, ou la version que retient B1 si elle est connue au
moment de la mesure).

**Charges.** Tailles 1, 4, 16 et 64 Mio (valeurs du design), et la taille que donne la règle du
défaut sur la machine (le plus grand de 2 Mio et de 128 pages, page **lue**), pour information. Par
taille, des cycles « prendre, écrire chaque page une fois (ce que fait le propriétaire, comme le
pré-chauffage `memory.prefault`), rendre » ; et, pour information, « prendre, rendre » sans écrire.

**Mesures.** Durée de la prise, de l'écriture complète et de la remise (µs : médiane, écart
interquartile, p99) ; empreinte du processus (`/usr/bin/footprint`, et `phys_footprint` comme en A5)
et mémoire résidente, avant la prise, après l'écriture, juste après la remise, puis à 10 ms, 100 ms
et 1 s ; part rendue = (empreinte après l'écriture − empreinte après la remise) ÷ taille.

**Règle de décision, écrite avant la mesure** (`core.md` §6.7) : `DirectBuffer` sur `memmap2` est
**retenu** s'il rend **au moins 90 %** de la mémoire (en empreinte) et si son coût est « dans le
bruit du banc d'allocation courant ». Sinon, `DirectBuffer` garde son interface et prend un `Vec`
dessous ; ses utilisateurs ne changent pas. Tout `unsafe` pour cela ne s'envisage qu'après cette
mesure et la recherche écrite de DEC-083.
**Question ouverte (n° 1 de la fin de page)** : la phrase « coût dans le bruit du banc d'allocation
courant » ne dit pas ce qui est comparé. Lecture proposée : à chaque taille, le cycle complet
(prise, écriture, remise) de `DirectBuffer` n'est pas plus lent au-delà du bruit que le même cycle
avec le témoin ; s'il ne l'est qu'au-dessus d'une taille, c'est une combinaison au sens de DEC-130 :
la plus petite taille à partir de laquelle il ne perd plus est publiée comme la donnée du seuil
`memory.block.direct_min_bytes`, dont le défaut ne change que par amendement.

**Conçu, non mesurable ici.** Les conseils de Linux sur un bloc direct (« remplir pour écrire »,
grandes pages, DEC-154) ; la mémoire anonyme sous Windows ; les pages de 4 et 64 Kio (les règles y
sont tenues par les tests de CI de T-CPU-16, pas leur coût) ; la première écriture sur une machine à
plusieurs nœuds mémoire.

### Complément B5 de `prep-maths` — `fearless_simd` face à `wide` (T-CPU-12)

| | |
|---|---|
| **Demandé par** | `core.md` §3.14, §10 (`fearless_simd` au banc seulement, DEC-154), §12 |
| **Informe** | `core-L2` (les séries de `t3dd_math`) : `fearless_simd` n'entre dans le workspace que par amendement, licence et chaîne vérifiées, s'il gagne |
| **Sortie** | `bench/resultats/P1/prep-maths-simd.json` (nom proposé) ; `prep-maths.json` et `prep-maths-rotation.json` restent tels quels |

**Question tranchée.** Sur les séries que `t3dd_math` écrit en `wide`, `fearless_simd` (choix du jeu
d'instructions à l'exécution) fait-il mieux que `wide` ?

**Candidates.** `wide` 1.7.1, dans les formes SoA du banc ; `fearless_simd` 1.0, version relevée sur
crates.io à l'écriture du banc. **Sa licence n'est pas vérifiée** (l'étude l'a lue sur 0.4.1) : le
banc la contrôle par `cargo deny` avec toute sa chaîne ; si elle n'est pas dans la liste blanche, le
complément n'est pas mesuré et le dit. Seule son interface sûre est appelée ; le résultat écrit le
jeu d'instructions que la bibliothèque a choisi en marche.

**Charges.** Les séries M1 (`f32`, `f64`), M5 (`f32`, `f64`), M6 (`f32`, `f64`), M7 (`f32` : la
boucle n'a pas de forme `f64`), M8 (`f32`, `f64`) et M9 (`f64` vers `f32`), aux quatre tailles du banc
(16, 1 024, 65 536, 1 048 576 éléments), mêmes données et mêmes graines que le banc 1, un thread,
même protocole. Les formes `wide` de M5 et M6 en `f64`, que le premier lancement n'avait pas, sont
écrites à côté. Exactitude : erreur face à la forme scalaire, comme au banc 1.

**Règle de décision, écrite avant la mesure** (DEC-130, `core.md` §12) : par série et par type, la
plus rapide au-delà du bruit aux quatre tailles. `fearless_simd` plus rapide : son entrée se décide
par amendement de `core.md` (licence et chaîne vérifiées) ; dans le bruit ou `wide` plus rapide :
`wide` reste. Si les tailles se contredisent sur une série, le banc publie la table et l'architecte
cherche la combinaison (DEC-130). Une forme moins exacte que la forme scalaire au-delà de ce que le
banc 1 admettait est signalée, quelle que soit sa vitesse.

**Conçu, non mesurable ici.** Ce qui fait l'intérêt de `fearless_simd` : le choix à l'exécution
entre les niveaux de x86-64 (SSE2, AVX2, au-delà). Ici, seul NEON tourne. **Question ouverte n° 2** :
un verdict « `wide` reste » rendu sur NEON seul ferme-t-il T-CPU-12, ou la question reste-t-elle
ouverte pour x86-64 jusqu'à une machine qui le mesure (le niveau x86-64-v3 livré à côté du niveau de
base, T-BUILD-2, couvre déjà une partie du besoin) ?

### Questions ouvertes de la seconde passe (`core.md`)

1. **B3** : que compare « coût dans le bruit du banc d'allocation courant » ? Lecture proposée
   ci-dessus (le cycle complet face au même tampon sur mimalloc, et le seuil comme combinaison).
2. **B5** : NEON seul suffit-il à clore T-CPU-12 ?
3. **B1 et complément 2** : si `core-L0` prend une 3.x plus récente, le verdict du complément 2
   (purge provoquée), mesuré sur 3.3.2, vaut-il encore ? Recommandé : jouer les modes `purge-zero` et
   `nudge` avec les deux versions dans la même session ; coût : dix processus de plus par mode.
