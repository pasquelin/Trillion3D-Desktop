# ordonnanceur — Troisième passe (2026-11-18) : `bench/prep-panne-systeme/` … Questions de la troisième passe (`ordonnanceur.md`) — tranchées par `ordonnanceur.md` §3.24, point 1
Index : [ordonnanceur.md](014-bancs-preparatoires-ordonnanceur.md)

## Troisième passe (2026-11-18) : `bench/prep-panne-systeme/`

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md` §1.8), sur `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` au commit `920ae5c` : §3.24 point 1
(panique attrapée par système), §8 (ligne T-JEU-8), §9 (`task.panic.on_system`), §12 (ligne « panique
d'un système ») et §13 (lignes DEC-204 et T-BUILD-1 amendé) ; sur `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` §8 (ligne
T-BUILD-1 amendé) et §15.18 (profils `game-release`, `panic = "unwind"`, et `web-release`,
`panic = "abort"`) ; sur T-JEU-8, T-BUILD-1 et T-WEB-2 (`docs/regles/03-techniques-de-pointe.md`),
DEC-204, DEC-130 et DEC-215. **Les parties A à F et la seconde passe ne changent pas.** Aucun chiffre
ci-dessous n'est une mesure.

| | |
|---|---|
| **Demandé par** | `ordonnanceur.md` §3.24 point 1 (« le banc `prep-panne-systeme` mesure la taille, la vitesse d'un graphe de systèmes et la durée de la récupération ; si le surcoût sort du bruit, le choix revient au mainteneur avec la mesure ») ; DEC-204 ; T-JEU-8 ; T-BUILD-1 amendé |
| **Informe** | le choix du profil du jeu livré (`game-release`, `panic = "unwind"`) et la frontière par lot de système ; voir « Le lot qu'il précède » |
| **Commande proposée** | depuis la racine du dépôt : `cargo run --manifest-path bench/prep-panne-systeme/Cargo.toml --target-dir target/bench/prep-panne-systeme --` ; la commande construit elle-même les quatre variantes ci-dessous, puis les lance ; parties choisies par `T3DD_PREP_PANNE_PARTS` (défaut : toutes) |
| **Sortie** | `bench/resultats/P1/prep-panne-systeme.json` |

**Question tranchée.** Que coûte au jeu livré la récupération d'une panique — le binaire compilé
avec `panic = "unwind"` et un `std::panic::catch_unwind` à la frontière de chaque lot de système —
face à un binaire compilé avec `panic = "abort"` : en taille de l'exécutable, en vitesse d'un graphe de
systèmes qui ne panique jamais, et, quand un système panique, en durée de la récupération jusqu'à sa
suspension au pas suivant et à l'événement `task.system_suspended` ?

**Ce qu'il ne mesure pas.** Le code de l'ordonnanceur (sa file, son graphe, ses workers) : c'est
`bench/ordonnanceur` (`ordonnanceur-L6`) et les tests de `ordonnanceur-L3` qui le jugeront ; le temps de
compilation ; la réponse `stop` de `task.panic.on_system` (un arrêt, pas une reprise) ; WebAssembly
(voir « Le chemin web ») ; Windows et Linux.

### La maquette

Bibliothèque standard seulement, plus `bench/shared` pour la partie « machine » ; aucune logique du
moteur, aucun `unsafe` (`#![forbid(unsafe_code)]`) ; la maquette la plus courte d'après les phrases de
§3.24 :

- **des systèmes** : 32 fonctions rangées dans une table et appelées par un appel indirect, comme un
  système qu'un module déclare ; chacune travaille sur ses deux colonnes `f32` de 65 536 lignes
  (`p += v × dt`, accès indexés, donc vérifiés : ce sont ces vérifications qui peuvent paniquer) ;
- **des emprunts** : chaque lot prend, pour chaque colonne qu'il touche, un **garde** — un compteur
  atomique augmenté à la prise et rendu par `Drop` —, comme les emprunts du nœud que le déroulement
  rend (§3.24) ; c'est ce qui donne au compilateur du travail de nettoyage à prévoir en `unwind` ;
- **un graphe de pas** : quatre étages de huit systèmes ; les systèmes d'un étage tournent en parallèle,
  l'étage suivant attend la fin du précédent ; chaque système est coupé en **lots** de lignes ;
- **des workers persistants** (threads créés une fois) ; les lots se distribuent par un compteur
  atomique partagé, la fin d'un étage s'attend en tournant sur un compteur atomique ; aucun verrou ;
  cette partie est identique dans toutes les variantes : **seule la frontière change** ;
- **la suspension** : un drapeau par système, lu au plan de chaque pas (plan nul s'il est levé) ;
  l'**événement** : un enregistrement (système, pas, message de la panique) poussé vers un thread
  lecteur ; la **relance** (`task.system.resume`) : le drapeau baissé.

### Les quatre variantes, et ce que chaque comparaison isole

Une variante est un exécutable à part. La frontière s'allume par une option de compilation du banc
(`boundary`), jamais par un commutateur à l'exécution, qui laisserait les deux chemins dans les quatre
binaires et fausserait la taille et l'optimisation.

| Variante | Profil | Frontière par lot | Rôle |
|----------|--------|:---:|------|
| A | `release` recopié du workspace (`panic = "abort"`) | non | **témoin** : les outils et les bancs aujourd'hui |
| B | le même | oui | le code de la frontière compilé là où rien ne déroule (outils, bancs ; le profil `web-release` aussi, en natif) |
| C | `game-release` recopié de `workspace.md` §15.18 (`inherits = "release"`, `panic = "unwind"`) | non | le déroulement seul |
| D | le même | oui | **la forme de DEC-204** : le jeu livré |

| Comparaison | Ce qu'elle isole |
|-------------|------------------|
| D contre A | **le surcoût de DEC-204**, celui que la règle lit |
| C contre A | ce que coûte la stratégie `unwind` seule |
| D contre C | ce que coûte la frontière quand le binaire déroule |
| B contre A | ce que coûte la frontière quand rien ne déroule |

À savoir : la bibliothèque standard livrée par Rust est compilée pour dérouler, quel que soit le
profil ; la reconstruire en `abort` demande un compilateur de nuit, exclu (DEC-212). Les chiffres
disent donc ce que la stratégie change à **notre** code et à celui des dépendances, comme pour le jeu
livré.

### Partie T — taille de l'exécutable

Les quatre exécutables, `strip = "symbols"` comme le profil du workspace. Mesures : taille du fichier ;
taille des sections de code et des tables de déroulement, lues par l'outil `size` du système (`-m`).
Comme la maquette est petite, une **masse de code** s'y ajoute : un programme plus gros, fait seulement
de bibliothèques tierces, construit en A et en C (**question ouverte n° 2** ; recommandé : les charges
chronométrées de `prep-ecs`, qui lient `bevy_ecs` et `hecs`). Masse de code : les charges de `prep-ecs` (question 2 tranchée par `ordonnanceur.md` §3.24 ; après les
lots, l'étape `game-release` de LT6 publie l'écart réel sur `p1-simulation`, qui va au mainteneur). Chaque exécutable est construit **deux
fois**, dossier de build vidé entre les deux : s'ils sont identiques à l'octet, un seul chiffre est
publié ; sinon les deux, et l'écart est signalé. Une taille est un compte : elle n'a pas de dispersion.

### Partie F — la frontière seule

Un thread. 10⁷ appels d'un lot vide, par l'appel indirect, après 10⁵ appels d'échauffement, dans les
quatre variantes. Mesure : ns par lot. C'est le pire cas en proportion : aucun travail ne cache le coût
de la frontière.

### Partie G — un graphe de systèmes qui ne panique pas

Le graphe de la maquette ; chaque système coupé en **1, 8 et 64 lots par nœud** (le coût de la
frontière se paie par lot) ; sur **1 worker** et sur **le nombre de cœurs du niveau le plus rapide**,
lu sur la machine (DEC-148) ; 1 000 pas par échantillon, après 100 pas d'échauffement ; les quatre
variantes. Mesures : temps d'un pas (p50 et p99 de chaque échantillon) ; ns par lot (temps du pas
divisé par le nombre de lots). Contrôle hors chronométrage : les colonnes finales sont identiques au bit
près dans les quatre variantes.

### Partie R — la récupération quand un système panique

Variante D seulement (en C, rien n'attrape la panique : le worker qui la porte mourrait). Le système n° 7 panique, au milieu de son lot, une
fois tous les 50 pas ; il est relancé 10 pas après sa suspension ; **200 paniques par échantillon**.
La panique part à deux profondeurs : dans la fonction du lot, et 32 appels plus bas, chaque appel
tenant un garde (le déroulement a alors 32 cadres et 32 gardes à défaire). Le crochet de panique est
celui du jeu livré (`ordonnanceur.md` §3.24, question 5 tranchée) : il copie le message dans l'événement
(ce que le journal recevrait) **et capture la pile d'appels sans la résoudre**
(`Backtrace::force_capture`) ; **cette mesure « avec capture » est la principale**, la même sans capture
est publiée pour information. `RUST_BACKTRACE` est
forcé à `0` et le résultat l'écrit.

| Mesure | Définition |
|--------|------------|
| déroulement | de l'instant juste avant l'appel qui panique au retour de `catch_unwind` (µs : p50, p99, max) |
| événement | du retour de `catch_unwind` à la réception de l'événement par le thread lecteur (µs : p50, p99, max) |
| pas de la panique | durée du pas où la panique a lieu, moins la médiane des pas sans panique |
| pas suivant | durée du pas d'après, système suspendu (plan nul), comparée à la médiane des pas sans panique |

**Contrôles** (hors chronométrage ; ce sont ceux des tests `panicking_system_is_suspended_others_run` et
`suspended_system_listed_and_resumed`, rejoués sur la maquette) : un événement et un seul par panique ;
tous les gardes rendus à la fin du pas (compteurs revenus à zéro) ; les 31 autres systèmes ont tourné à
chaque pas ; le système suspendu ne tourne plus jusqu'à sa relance, puis tourne de nouveau.

### Partie X — contrôle en `abort`

La variante B, lancée dans un processus enfant avec un système qui panique : le processus doit s'arrêter
par le signal d'abandon, sans aucun pas de plus. Ni chronométré ni décidant : il prouve que la
récupération n'existe que si le binaire déroule (§3.24).

### Protocole

- Contraintes de la seconde passe de `core.md` et des « Contraintes communes » de cette page : Rust
  1.100.0, `apple-m2`, sans instrumentation, projet Cargo autonome hors du workspace.
- **Machine au repos demandée** ; sinon la levée du refus est décidée par l'agent qui conduit le chantier
  (DEC-103), et le résultat le dit, charge avant et après.
- **15 échantillons** par cas en F et en G ; **10 échantillons** de 200 paniques en R (2 000
  récupérations). Les variantes se lancent **en tourniquet** (A, B, C, D, puis B, C, D, A…), pour qu'une
  dérive de la machine ne tombe pas sur une seule variante.
- **Statistique** : médiane, écart interquartile publié ; un écart ne se lit que s'il dépasse **deux fois
  le plus grand écart interquartile** des deux séries comparées (DEC-103) ; le résultat publie, pour
  chaque comparaison, le rapport des médianes, les deux écarts interquartiles et le verdict « au-delà du
  bruit » ou « dans le bruit ». Le p99 d'un échantillon de 1 000 pas est lisible ; au-delà, un centile
  est publié comme indicatif.
- **Durée, estimée, pas mesurée** : quatre constructions de la maquette et deux de la masse de code,
  chacune deux fois (quelques minutes), puis de l'ordre de 5 minutes de mesure ; l'auteur du banc la
  remplace par la durée relevée.

### Règle de décision, écrite avant la mesure (DEC-204, lu avec DEC-130)

Lignes de vitesse : F, et G aux trois nombres de lots par nœud et aux deux nombres de workers, p50 et
p99.

1. **D contre A dans le bruit sur toutes les lignes de vitesse** : le choix de DEC-204 est confirmé pour
   la vitesse (`game-release` en `unwind`, frontière par lot).
2. **D plus lent que A au-delà du bruit sur au moins une ligne**, quelle que soit la taille de l'écart :
   le choix **revient au mainteneur avec la mesure** (DEC-204). Avant de le lui présenter, l'architecte
   lit la décomposition et cherche la combinaison (DEC-130) : si seule la frontière coûte (D contre C
   au-delà du bruit, C contre A dans le bruit), une frontière par nœud au lieu de par lot, par
   amendement de §3.24, remesurée (question 4 tranchée : elle tient les promesses de §3.24 si les lots
   réservés et abandonnés comptent comme finis et si l'événement n'est émis qu'une fois par nœud et par
   pas) ; si c'est la stratégie elle-même (C contre
   A au-delà du bruit), la frontière n'y peut rien, et le mainteneur reçoit la mesure telle quelle.
3. **D plus rapide que A au-delà du bruit** : publié ; le choix de DEC-204 reste (l'option la plus
   rapide, DEC-130).
4. **B contre A** : si la frontière coûte au-delà du bruit là où rien ne déroule, l'architecte amende
   §3.24 pour qu'elle ne soit compilée que dans un binaire qui déroule (`cfg(panic = "unwind")`, stable
   depuis Rust 1.60) : les outils, les bancs et le chemin web ne la paient plus. Dans le bruit : rien ne
   change.
5. **Taille (partie T)** : un compte, sans bruit ; la règle de DEC-103 ne s'y applique pas. Lecture
   stricte de DEC-204 : tout octet de plus de D sur A (maquette) et de C sur A (masse de code) est un
   surcoût hors du bruit, publié en octets et en part de l'exécutable, et présenté au mainteneur avec
   la mesure, **sans seuil ni catégorie** (`ordonnanceur.md` §3.24, question 1 tranchée ; DEC-130), et
   toujours de la même façon : l'écart en Kio et en %, sur la masse de code ; le détail, sections de code
   et tables de déroulement ; les chiffres de vitesse et de récupération ; le repli par nœud de la règle 2,
   comme option.
6. **Récupération (partie R)** : publiée, **sans seuil** : le design n'en donne pas, et le chemin de la
   panique n'est pas le chemin chaud (§3.24). Les contrôles doivent passer : un contrôle qui échoue (un
   garde non rendu, deux événements, un autre système arrêté) est un défaut de la maquette ou de la
   prémisse du design, revu avant la porte (question 3 tranchée : publiée sans seuil).

### Le lot qu'il précède

Aucun lot ne le nomme dans sa colonne « Dépend de » (`ordonnanceur.md` §14, `P1-lots.md` §1.8) : il
précède **la porte de `ordonnanceur.md`**, donc tous ses lots. Le code dont il confirme le choix vit
dans trois lots, qui changeraient par amendement avant leur lancement si le mainteneur choisissait
autrement après une mesure hors du bruit : `ordonnanceur-L3` (le `catch_unwind` par lot de système, la
suspension, `panicking_system_is_suspended_others_run`, `panic_in_template_node_stops_in_order`),
`ordonnanceur-L5` (`task.system_suspended`, `task.system.resume`, `task.panic.on_system`,
`suspended_system_listed_and_resumed`) et `core-L0` (la table du profil `game-release`, `workspace.md`
§15.18), avec l'étape `game-release` de LT6.

### Le chemin web (`abort`)

**Ce qui se mesure ici** : seulement le natif. Les variantes A et B disent, sur arm64, ce que coûte le
code de la frontière quand rien ne déroule (règle 4) ; c'est le cas du profil `web-release`, mais
compilé pour la machine, pas pour WebAssembly.

**Conçu, non mesuré** : le module WebAssembly compilé avec `web-release`. La cible WebAssembly et un
moteur d'exécution ne sont installés qu'en CI, jamais sur la machine du mainteneur (`workspace.md`
§15.18) ; la taille du `.wasm` est la question de `prep-web-wasm-compile` (étude de l'export web, §8),
pas de ce banc. Le déroulement sous WebAssembly n'est pas mesuré : ce n'est pas une option du chemin
web (DEC-215, T-WEB-2 : `panic = "abort"`, une panique arrête la page ou le module de jeu, et rien du
moteur ne dépend de la reprise).

### Machine et plateformes (DEC-148)

Le banc tourne sur **arm64** sous macOS, sur la machine de mesure du moment : ses chiffres ne valent que
pour elle. **Conçu, non mesurable ici** : x86-64 sous Linux (tables de déroulement d'un autre format),
Windows (un autre mécanisme de déroulement, donc une autre taille et un autre coût), Android, iOS et les
consoles. Un chiffre de cette machine ne se transpose pas à une autre ; DEC-204 se relit sur chaque
plateforme quand une machine la mesure.

**Sorties et nettoyage (DEC-131).** Le résultat JSON seul ; les exécutables et les dossiers de build
des variantes et de la masse de code s'effacent après la mesure versée ; la sortie d'erreur du crochet
par défaut, s'il est lancé, va dans un dossier temporaire effacé à la fin de la commande.

### Questions de la troisième passe (`ordonnanceur.md`) — tranchées par `ordonnanceur.md` §3.24, point 1

Réponses, dans l'ordre : (1) lecture stricte gardée : tout écart de taille va au mainteneur, sans seuil ni
catégorie, toujours présenté de la même façon ; (2) les charges de `prep-ecs` conviennent avant la porte, `p1-simulation`
à LT6 ensuite ; (3) récupération publiée sans seuil ; (4) frontière par nœud valable à deux conditions
(lots réservés comptés finis, un seul événement par nœud et par pas) ; (5) oui, la pile est capturée
sans être résolue, la mesure avec capture est la principale. **Aucun lot n'attend ce banc** : il
précède la porte de `ordonnanceur.md`. Les questions telles qu'elles étaient posées :


1. **La taille et DEC-204.** Une taille n'a pas de bruit : lue strictement, DEC-204 renvoie au mainteneur
   tout octet de plus, donc presque sûrement. Recommandé : cette lecture stricte (la taille est
   présentée au mainteneur avec la vitesse) ; l'architecte dit s'il lit DEC-204 autrement (par exemple :
   seule la vitesse décide, la taille est publiée).
2. **La masse de code de la partie T** : les charges de `prep-ecs` (bibliothèques tierces seulement)
   conviennent-elles ? L'exemple `p1-simulation`, plus représentatif, n'existe qu'après les lots, donc
   après la porte.
3. **Un budget pour la récupération ?** Le design n'en donne pas. Recommandé : publiée seulement ;
   sinon, l'architecte fixe un budget absolu (par exemple, la récupération tient dans le pas où elle a
   lieu).
4. **La frontière par nœud comme combinaison** : une frontière par nœud au lieu de par lot changerait-elle
   ce que §3.24 promet (les lots qui n'ont pas commencé ne sont pas pris ; ceux qui tournent finissent) ?
   À dire avant la mesure, pour que la règle 2 ait sa combinaison prête.
5. **Le crochet de panique du jeu livré** capture-t-il la pile d'appels ? Si oui, la mesure « avec
   capture » de la partie R devient la mesure principale.

---

