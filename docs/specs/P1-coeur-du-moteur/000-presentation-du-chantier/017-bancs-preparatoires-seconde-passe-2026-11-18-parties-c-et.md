# ordonnanceur — Seconde passe (2026-11-18) : parties C et D élargies (B3 et B2 de l'étude) … Questions ouvertes de la seconde passe (`ordonnanceur.md`)
Index : [ordonnanceur.md](014-bancs-preparatoires-ordonnanceur.md)

## Seconde passe (2026-11-18) : parties C et D élargies (B3 et B2 de l'étude)

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md` §1.8), sur `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.23, §10 (table « notre boucle de
workers, ou une bibliothèque de tâches ») et §12 (« Tests et mesures de la seconde passe », ligne
« barre de D et files élargies », T-NON-11), et sur l'étude `etude-p1-ordonnanceur-frame.md` §2.3 et
§6 (B2, B3). **Les parties A à F ci-dessus ne changent pas** ; les ajouts sont marqués C4, C5 et
« D, candidates de la seconde passe ». Aucun chiffre ci-dessous n'est une mesure.

**Contraintes.** Celles de la seconde passe de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/007-bancs-preparatoires-core.md`
(« Contraintes communes de la seconde passe »), en plus des « Contraintes communes » ci-dessus.
Toolchain : **1.100.0** (DEC-118) pour les ajouts, et pour toute la mesure si les parties A à F ne
sont pas encore mesurées à leur lancement (aucun résultat de ce banc dans `bench/resultats/P1/` le
2026-11-18). Les ajouts tournent **dans le même lancement** que les parties A à F (une seule
fenêtre calme, une seule construction) ; si les parties A à F étaient mesurées avant, les ajouts
écrivent un fichier à part (`bench/resultats/P1/prep-ordonnanceur-tour2.json`, nom proposé). DEC-148 :
les nombres de threads des ajouts se disent en rapport de ce qui est lu (1, 2, 4, le nombre de cœurs
du niveau le plus rapide, tous les processeurs logiques), pas en nombres de la machine de mesure.

### D, candidates de la seconde passe (B2) : `forte` et `bevy_tasks`

**Question tranchée.** La barre de vitesse que l'ordonnanceur du moteur devra franchir dans
`bench/ordonnanceur` est-elle plus haute quand on y met les deux autres bibliothèques de tâches que le
design a lues (§10) ?

| Candidate | Version | Forme |
|-----------|---------|-------|
| `forte` | **à relever** : le design a lu `1.0.0-beta.2`, l'étude a vu `1.0.0-alpha.4` sur docs.rs ; l'auteur du banc prend la dernière publiée sur crates.io et l'écrit | son réservoir de threads, réglé au même nombre de threads ; `join` et ses portées pour D1 à D3 |
| `bevy_tasks` | 0.20.1 (lue par le design), avec l'option qui donne plusieurs threads | un réservoir construit au même nombre de threads ; ses portées pour D1 à D3 |

Licences (MIT OR Apache-2.0 d'après l'étude) et chaîne refaites par `cargo deny` avec le `deny.toml`
du dépôt. Une candidate qui ne se construit pas en Rust 1.100.0 ou ne passe pas `cargo deny` est
retirée, et la fiche du banc le dit.

**Charges et mesures.** D1 à D4, inchangées, mêmes mesures (temps de frame p50 et p99, efficacité,
allocations par frame en régime établi, et pour D4 le temps jusqu'à ce que les threads travaillent).
Les allocations de `bevy_tasks` (une tâche allouée par lancement, lu par le design) sont publiées.

**Règle de décision, écrite avant la mesure** : celle de la partie D, sur **quatre** candidates au
lieu de deux — la barre est, pour chaque charge et chaque centile, le meilleur temps des quatre ;
l'ordonnanceur du moteur doit faire au moins aussi bien, avec zéro allocation par frame. Repli dans
le bruit : aucun changement de choix (le critère « capable » de DEC-102 a déjà tranché, §10).

### C4 et C5, partie C élargie (B3) : file à blocs, Chase et Lev, `crossbeam-deque`

**Question tranchée.** Une file de vol découpée en blocs (la famille de BWoS, OSDI 2023 : voleurs et
propriétaire travaillent rarement sur le même bloc) fait-elle mieux que la file de Chase et Lev, sur
la charge réelle du moteur — **peu de tâches**, une plage coupée en deux — et sur **des millions de
petites tâches** ? C'est la confirmation, ou non, de T-NON-11 (« ne pas changer Chase–Lev »).

**Candidates.** Ce banc ne contient aucune file écrite par nous (contrainte de cette demande, en tête
de page) :

| Forme | Ce qui la porte dans ce banc |
|-------|------------------------------|
| Chase et Lev | `crossbeam-deque` 0.8.8 (`Worker`, `Stealer`), déjà candidate de C1 : même algorithme, tampon qui grandit |
| file à blocs | **une bibliothèque publiée en Rust, à trouver par l'auteur du banc** (recherche sur crates.io, licence, `cargo deny`, ancienneté) ; l'étude n'a vérifié ni le code ni la licence de BWoS |
| file de vol à capacité fixe | pour information, une bibliothèque publiée de cette forme si elle existe (piste non vérifiée : `st3`), plus proche de la file fixe du moteur |

Si aucune file à blocs publiée n'est admissible, C4 et C5 ne mesurent que les autres formes, le
résultat le dit, et la question revient à l'architecte (question ouverte n° 1 ci-dessous).

**Charges** (valeurs proposées par la fiche, réglages du banc) :

- **C4 « peu de tâches »** (la charge réelle) : à chaque frame, chaque participant reçoit une plage
  de B blocs et la coupe en deux à chaque prise (moitié haute poussée, moitié basse gardée), jusqu'au
  bloc ; un bloc coûte le calcul de D1 sur 256 éléments ; les voleurs prennent des moitiés. Une file
  ne porte donc jamais plus de ⌈log₂ B⌉ entrées. B ∈ {64, 1 024} ; participants aux nombres
  ci-dessus ; 1 000 frames après 100 d'échauffement. (Le moteur coupe à la demande, §3.7 du design :
  ce découpage-là se mesure dans `bench/ordonnanceur`, qui demande son code.)
- **C5 « millions de petites tâches »** : un propriétaire pousse 2²⁰ tâches presque vides par frame,
  tous les autres volent ; puis chaque participant pousse et reprend les siennes pendant que les
  autres volent ; 100 frames après 10.

**Mesures.** Temps de frame (p50, p99) ; ns par poussée, par reprise, par vol réussi et par vol à
vide ; part des vols à vide ; allocations par frame en régime établi (`stats_alloc`, comme C1).

**Règle de décision, écrite avant la mesure** (`ordonnanceur.md` §12, DEC-130) :

1. **Admissibilité** : une forme qui alloue en régime établi (au moins une allocation sur les frames
   gardées) ne peut pas être la file locale du moteur (zéro allocation sur le chemin d'une frame,
   `07-conventions-rust.md`) ; sa vitesse est publiée, elle n'entre pas dans la règle.
2. **Sur C4** (charge réelle) : dans le bruit, **Chase et Lev reste** (T-NON-11). Si une file à blocs
   admissible est plus rapide **au-delà du bruit**, T-NON-11 est rouvert : l'architecte amende
   `ordonnanceur.md`, chiffres à l'appui (DEC-130 : tout gain lisible compte).
3. **C5** est publié : un gain sur C5 seul ne change pas la file du moteur (ce n'est pas sa charge),
   il se note pour un usage qui en aurait (aucun en P1).
4. Les temps de C4 et C5 s'ajoutent à la barre de C : la file fixe du moteur, mesurée dans
   `bench/ordonnanceur`, doit les égaler, comme ceux de C1.

**Conçu, non mesurable ici.** Plus de 12 processeurs logiques ; plusieurs domaines de cache ou
nœuds mémoire (B5 de l'étude, `bench/ordonnanceur`, conçu) ; une mémoire au modèle fort (x86-64),
où le gain des files à blocs sur les barrières du propriétaire n'est pas le même qu'ici, sur ARM.

**Sorties et nettoyage.** Dans le résultat de la mesure principale (ou le fichier à part
ci-dessus) ; rien d'autre ne reste.

### Questions ouvertes de la seconde passe (`ordonnanceur.md`)

1. **C4 et C5 sans file à blocs publiée** : la comparaison attend-elle `bench/ordonnanceur`, ou une
   maquette d'une file à blocs (plus qu'une « boucle de référence », donc contraire à la règle de
   cette demande) est-elle admise dans ce banc ? Recommandé : attendre, et publier les autres formes.
2. **`forte`** : quelle version (bêta lue par le design, alpha vue par l'étude) ? L'auteur du banc
   prend la dernière publiée et l'écrit ; si elle est plus ancienne que celle que le design a lue, il
   le signale.

---

