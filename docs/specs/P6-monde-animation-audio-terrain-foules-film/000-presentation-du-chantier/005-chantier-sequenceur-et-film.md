# P6e — Séquenceur et film

| | |
|---|---|
| **But** | Faire du moteur un outil de cinéma et de vidéo : un séquenceur à pistes, des caméras de cinéma, un rendu image par image hors du temps réel, une file de rendu, l'export (images EXR, suites d'images, vidéo), des passes de composition et une gestion des couleurs de bout en bout, avec la ferme de calcul pour les longs rendus. |
| **Spec d'entrée** | aucune spec de l'app de référence nouvelle ; la référence est l'étude `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md`. À connaître : `docs/specs/P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation/001-trillion3d-sequenceur-et-navigation.md` (partie A : notions du séquenceur web) |
| **Études d'entrée** | `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` (DEC-177, DEC-181 à DEC-184) ; à connaître : `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/002-etudes-etude-image-temporelle.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/002-etudes-etude-animation.md`, `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md` |
| **Designs à produire** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation/006-sequenceur-et-film-sommaire-et-validation.md`, `rendu-film.md`, `sorties-et-couleur.md` |
| **Porte** | **STOP-design** après chaque design, et un **conseil en brevets du séquenceur avant le premier design** (DEC-184). |
| **Dépend de** | P6b validé ; s'appuie sur P1 (temps rationnel, code temporel, horloge image par image, pistes, commandes datées), P3 (passes d'identifiants et AOV), P3c (accumulation, couleurs), P4 (conteneur, import et export), P6b (animation, audio, particules, caméra), P9b (ferme de calcul) |

P7 dépend de P6e : l'ordre est P6b, P6d, P6e, P7. Raison : une séquence appelle des
commandes et du code de jeu, et le code de jeu doit pouvoir lancer, arrêter et lire une
séquence ; les points d'accroche du séquenceur sont donc prêts avant le code de jeu
(DEC-182). Ce chantier tranche la partie « séquenceur » de la question O-3.

## Études d'entrée obligatoires (DEC-150)

Ces études sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (T-FILM-1 à T-FILM-12, T-NON-19, T-NON-21), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` | temps rationnel et code temporel (posés en P1) ; mode « image par image » sans saut ni interpolation devinée ; séquenceur à pistes visant une propriété par identité, temps en entiers ; rendu par accumulation (obturateur, ouverture) ; sorties EXR, suites d'images, AV1 et codecs du système, ProRes seulement par le système ; passes de composition et Cryptomatte ; gestion des couleurs ; file de rendu reprenable et ferme (DEC-181, DEC-182, DEC-184) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md` | rendu audio hors temps réel déterministe, suite de longueurs de bloc à cadence rationnelle, export multipiste, LTC, IAMF (T-AUD-4, T-AUD-15) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/002-etudes-etude-effets-visuels.md` | pistes d'effets, effets déterministes par graine, repères d'état, rendu image par image identique au bit près sur une machine et à tolérance FLIP-image entre GPU, chemin sans atomiques ordonnés (T-EFX-25, T-EFX-26 ; DEC-201) |
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/002-etudes-etude-code-de-jeu.md` | le plan du séquenceur est un comportement de la pile de caméra de jeu, comme les autres (T-JEU-14 ; DEC-206) |
| `etude-editeur.md` | évaluation sans état, table de recherche compilée, pré-roulement et cache des choses à état, OpenTimelineIO écrit en Rust ; brevets de séquenceur lus (T-EDI-15 à T-EDI-17, T-NON-56 ; DEC-210, DEC-181) |

## Pourquoi ce chantier

Le mainteneur veut que le moteur ne serve pas qu'au jeu : on doit pouvoir faire de la vidéo
par séquence et avoir les outils des autres applications 3D (DEC-177). Le séquenceur servait
aussi les jeux (cinématiques, scènes jouées) sans avoir de chantier : la question O-3 le
laissait ouvert. Le placer juste après P6b, quand l'animation, le son, les particules et la
caméra existent, lui donne ce dont il se sert. Tout est un module que le projet choisit
(DEC-101) : un jeu qui n'en veut pas ne le paie pas ; choisi mais éteint, il ne coûte rien.

## Designs et crates

| Design | Contenu | Crate |
|--------|---------|-------|
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation/006-sequenceur-et-film-sommaire-et-validation.md` | Pistes qui visent une propriété par identité stable ; temps en ticks entiers, cadence rationnelle de la séquence ; courbes à plusieurs interpolations et bords déclarés ; sous-séquences avec décalage et échelle ; plans (caméra, intervalle, surcharges de scène) ; pistes d'événements et de commandes datées sur le temps de la séquence ; caméras de cinéma physiques (focale, ouverture, obturateur, sensibilité, distorsion) ; échange par OpenTimelineIO et USD ; édition dans l'éditeur | `t3dd_sequencer` (provisoire, DEC-015) |
| `rendu-film.md` | Mode d'horloge image par image de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; extraction de la scène à un instant arbitraire ; accumulation d'échantillons temporels et spatiaux (flou de mouvement et profondeur de champ exacts) ; débruitage en option ; file de rendu : travaux reprenables, annulables, avec progression ; ferme de calcul avec P9b | `t3dd_film` (provisoire) |
| `sorties-et-couleur.md` | Sorties : EXR multicouche, suites d'images, AV1, codecs du système, ProRes seulement par l'encodeur du système ; passes de composition (profondeur, normales, vecteurs, albédo, direct, indirect, ombre, identifiants) et Cryptomatte ; gestion des couleurs de bout en bout (espace colorimétrique de chaque couleur, ACES, HDR, lecture des configurations OpenColorIO, opérateurs écrits en Rust) | `t3dd_film_output` (provisoire) |

Aucun codec propriétaire n'est écrit par nous (T-NON-19). Les bibliothèques à licence hors
liste blanche (DEC-061) sont exclues ; la licence de chaque dépendance est lue contre
`deny.toml` avant son entrée. Toute bibliothèque C ou C++ passe par une crate-frontière,
après la recherche d'une solution sans `unsafe` (DEC-083).

## Brevets (DEC-184)

Un conseil en brevets relit **avant le premier design** les brevets du séquenceur relevés
par l'étude (dont le montage d'animation à paires de clés US 8,134,558, dont l'accord n'est
pas confirmé) et ceux des séquenceurs modernes, qui n'ont pas été recherchés. Le brevet
Avid US 6,686,918 sur le montage non linéaire est vraisemblablement expiré, à confirmer. La
liste du conseil de DEC-161 et DEC-172 s'allonge de ces brevets. D'ici là, rien d'écrit qui
dépende d'une édition par paires de clés (T-NON-21).

## Multijoueur par défaut (DEC-136)

Une séquence est un état de jeu comme un autre : son temps de lecture, son état et ses
événements entrent dans la photo du monde ; en réseau, le serveur qui fait foi lance la
séquence et chaque client la rejoue au même temps de séquence ; une séquence jouée par des
clients est la même que celle d'une partie solo. Le rendu de film, lui, n'est jamais un
état de jeu : il se fait dans un processus qui ne joue pas.

## Dans l'éditeur (DEC-063)

Fenêtre de séquence (pistes, courbes, plans), contrôle de lecture, aperçu image par image,
panneau de la file de rendu et de ses travaux, choix des sorties et des passes. Chaque
action est une commande (règle n°3). Le travail de l'éditeur est celui de P8, branché sur ce
chantier.

## Chemins bloqués sans le matériel (DEC-142, DEC-148)

Aucune fonction n'est absente parce qu'une machine ne la porte pas. L'encodage vidéo
matériel (Vulkan Video, Media Foundation, VideoToolbox, VAAPI) est écrit pour chaque
plateforme ; là où la machine ne l'a pas, le chemin est bloqué et visible, et l'encodage
logiciel prend le relais. Le débruitage par réseau GPU a son plancher : l'accumulation pure
converge toujours. Aucun chiffre d'une plateforme ne vaut pour une autre.

## Défauts visés

| Défaut | Ce que P6e doit montrer |
|--------|-------------------------|
| D2 | Les travaux de rendu, l'encodage et l'écriture des images tournent en parallèle, sans bloquer la frame de l'éditeur. |
| D4 | Zéro allocation par image dans l'évaluation des pistes, prouvée par test. |
| D10 | Une séquence modifiée se relit sans relancer l'éditeur. |
| D16 | Une piste sans clé qui change ne coûte rien ; une séquence arrêtée ne coûte rien. |

## Techniques

| MUST dans la première version | SHOULD / NICE |
|-------------------------------|---------------|
| T-FILM-1, T-FILM-2, T-FILM-3, T-FILM-5, T-FILM-7, T-FILM-9, T-FILM-10 | T-FILM-4, T-FILM-6, T-FILM-8, T-FILM-11, T-FILM-12 |

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| Temps rationnel | `prep-temps-rationnel` | images perdues sur 24 h à 24000/1001, 30000/1001, 60000/1001 et 120 ; aller-retour du code temporel |
| Image par image | `prep-image-par-image` | empreinte identique au bit près, aucun saut sur 10⁵ images |
| Pistes | `prep-pistes` | ns par courbe pour 10⁵ courbes à 10 clés, erreur d'aller-retour du document |
| Accumulation | `bench/film-accumulation` | erreur contre l'image de référence (DEC-075) selon le nombre d'échantillons |
| Sorties | `bench/film-export` | débit d'écriture EXR, durée et débit par codec |
| Passes | `bench/film-passes` | coût GPU à 4K |
| Couleurs | `bench/film-couleur` | conformité des transformations contre OpenColorIO |
| Ferme | `bench/film-ferme` | reprise après coupure, débit sur N nœuds |
| C-1, C-2, C-5, C-8, C-9 | — | toujours mesurés |

Aucun chiffre de l'étude n'est une mesure faite chez nous. Les bancs `prep-temps-rationnel`
et `prep-pistes` s'écrivent avant la validation des amendements de P1 (DEC-181). Les
chemins matériels (encodage GPU, plusieurs plateformes) sont « conçus sans être mesurés »
jusqu'à une machine qui les porte. Exemple : `examples/p6e-film`, une séquence à deux plans
et une caméra de cinéma, rendue image par image en EXR et en AV1, pilotée par commandes.

## Surface de commande minimale

- séquence : créer, charger, lire, arrêter, se placer à un temps, lister ses pistes et ses plans ;
- pistes : ajouter une piste visant une propriété, poser, déplacer et effacer une clé ;
- caméra : régler la caméra physique d'un plan ;
- rendu : soumettre, suivre, annuler et reprendre un travail (`render.job.*`), lister les passes et les sorties ;
- couleurs : lire et régler l'espace de travail et la vue ;
- échange : exporter et importer un montage OpenTimelineIO, exporter l'animation en USD.

## Déroulé

1. Faire relire les brevets du séquenceur par un conseil ; relire l'étude ; lancer les bancs `prep-*`.
2. Rédiger les trois designs, relecture de conformité, **STOP-design** pour chacun.
3. Après validation : implémenter par lots, mesurer.
4. `docs/specs/000-suivi/RAPPORT-P6e.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Les trois designs portent `Statut : VALIDÉ`.
- [ ] Une séquence se joue, se rend image par image sans saut et s'exporte en EXR et en vidéo.
- [ ] Le rendu d'un même instant donne la même image au bit près à chaque lancement.
- [ ] Les passes de composition et la gestion des couleurs sont écrites et testées.
- [ ] Le travail de rendu se reprend après une coupure, sur une machine ou sur une ferme.
- [ ] Tout se pilote par commandes ; les chemins bloqués sont visibles.
- [ ] Le rapport est déposé.
