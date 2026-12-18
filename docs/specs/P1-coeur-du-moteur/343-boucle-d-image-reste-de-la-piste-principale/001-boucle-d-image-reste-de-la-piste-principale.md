# 343 — `frame-L7-suite`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : ce que `frame-L7` (spec 092) laisse, sans promesse retirée (DEC-264)

## Ce que le lot écrit

Ce contenu vient de l'ancien amendement frame 70 (DEC-322), constaté par essai le 2026-12-17.

1. **`frame.output.rate_hz`.** Déclare ce réglage (portée `output`, `Option<Rate>`, vide par défaut, design de la boucle d'image §9). Donne-lui une lecture publique pour tout étage : un étage lit sa cadence dans les copies de sa portée. Aujourd'hui, aucun code ne le déclare.
2. **L'étage d'essai de l'exemple.** Écris `output_stage` dans la bibliothèque de l'exemple, servi par le module du jeu (`demo`) : `request_service` à la préparation, `serve` qui dépose l'étage une fois et garde son bail. Son graphe : nœud racine exclusif (`ImageInput::apply_settings`, `OutputCadence::take_slot`, `choose` quand la cadence change, `instant`, `CpuInterpolation::apply` et `sample`), puis l'empreinte des transformations affichées, dans un anneau réservé à l'ajout. Il attend le point 1.
3. **Lockstep, B6 et la seconde passe.** `lockstep_output_is_a_function_of_image_number`, le mode « repos puis reprise » et le script image par image. Ils attendent l'étage.
4. **Le rejeu des valeurs de pas.** `frame.fingerprint.every_ticks` (une empreinte au contrat du pas, rangée dans l'historique) ; `DatedItem::StepValues` (quota de chaque famille, durée d'un pas variable), que le nœud 1 applique au lieu de calculer. Fichiers : `crates/t3dd_frame/src/track/dated.rs` et la ligne du nœud 1. Essais : `family_quota_is_recorded_and_replayed`, `variable_step_is_recorded_and_replayed`.
5. **Deux allocations de C-2.** La sonde de l'ordonnanceur a vu `frame.step.boundary` allouer 640 octets à la fin des pas d'un `frame.step`. Elle a vu `frame.service.settings_publication` allouer environ 2 000 octets à chaque changement d'un réglage. Remesure-les au départ (`frame-publication-sans-allocation` a pu en fermer une). Corrige ce qui reste (DEC-080). Mets alors ces transitions et le changement de cadence de sortie (60 → 240 → 60 Hz) dans `frame_transitions_allocate_nothing`. Fais-y aussi tourner le module du jeu : ses naissances et ses morts faisaient allouer `frame.step.close` et `frame.step.publish`, ce que `frame-publication-sans-allocation` (spec 341) a dû fermer.
6. **Constats hors de la boucle d'image, à vérifier au départ.** (a) `script.run` n'est pas exact au pas : une ligne relevée au pas 10 a été appliquée au pas 22 en temps réel et au pas 48 au plus vite. Proposé (`commandes`) : dater chaque ligne au pas relevé (`CallRequest::at`) et la donner en avance. (b) `ScriptRun` prend la première réponse `pending` sans travail d'un appel tenu pour son résultat. Proposé : attendre la réponse finale. (c) Les commandes du monde (`world.get_fingerprint`) n'étaient pas inscrites dans l'hôte du jeu. Chacun de ces constats encore vrai devient une case de `A-FAIRE-DANS-L-ORDRE.md` avant tout code.
7. **Le script de l'exemple joue des actions de jeu.** `frame-joueur-zero` (spec 342) a posé le joueur 0 sur la piste principale. Ajoute des lignes `demo.move` à `scripts/frame-replay.jsonl`, pour que `replay_is_exact_across_rates` rejoue aussi des actions de jeu. Ajoute un essai qui pose une pause à la main pendant un rejeu et vérifie que le monde reste le même.


## Précisions écrites par le lot (2026-12-18)

1. **Borne de `frame.output.rate_hz`.** Le contrôle d'un ensemble de réglages ne voit que son ensemble. La borne haute est donc `IMAGE_RATE_MOST_HZ` (4 000), le haut de la plage de `frame.history.image_rate_ceiling_hz`, et non la valeur de ce plafond. Une cadence au-dessus du plafond garde un historique d'images plus court, comme le design le dit déjà.
2. **Étage d'essai sans cadence.** Vide, l'étage demande sa première image, qui lit ses copies, puis seulement les images du système. Il garde la règle de dessin par défaut (`WhileAwake`) : aucun réglage `frame.output.redraw` n'existe encore.
3. **Cadence des pas vue par l'étage.** `frame.sim.rate_hz` est un réglage de piste, absent des copies d'un étage. Le module du jeu le lit dans les copies du monde à son service. La racine de l'image redemande ce service quand le pas le plus récent ne dure pas une période de la cadence tenue.
4. **Réserves de l'étage d'essai.** L'interpolation est réservée pour les mobiles des règles du jeu (`demo.spawn_per_step` × `demo.lifespan_steps`) et pour les pas en attente au plus (`frame.pipeline.max_pending_ticks` ou sa règle `auto`). L'anneau des empreintes tient `frame.history.span_ms` d'images à `frame.history.image_rate_ceiling_hz`. Les mobiles portent `CpuInterpolated`.
5. **Empreinte d'une image.** Hachage de contenu du dépôt (`ContentHasher`, BLAKE3) sur l'instance, la position, la rotation et l'échelle de chaque transformation affichée, en petit-boutiste. Aucun algorithme neuf : rien à chercher au titre de DEC-313.
6. **Dépendances de l'exemple.** Le manifeste de l'exemple prend `t3dd_tasks` (le graphe de l'image) et `t3dd_collections` (files sans verrou, hachage) en dépendances normales. Ce sont des crates du dépôt, aucune dépendance extérieure.
7. **Allocations de C-2, remesurées.** `frame.service.settings_publication` n'alloue plus au-delà de la surface de `setting.set`. Les 640 octets de `frame.step.boundary` sont l'enveloppe que la frontière remet pour tenir la réponse de `frame.step` (`hold_its_answer`, `crates/t3dd_command/src/boundary.rs`) : la seule allocation de ce chemin, écrite dans le design des commandes. L'essai la compte dans la surface de `frame.step` (taille d'une `Envelope`). La retirer demande une réserve d'enveloppes dans `t3dd_command`, hors des fichiers de ce lot.
8. **Échauffement de l'essai des transitions.** Les voies des emplacements et leurs rechanges montent au plus haut qu'un lot demande ; la taille des lots suit le temps de la machine. L'essai joue donc la suite trois fois avant la passe mesurée, et démarre la sortie à 60 images par seconde, cadence où elle revient.
9. **Actions de jeu du script de l'exemple.** Trois lignes `demo.move` (pas 1 000, 2 000 et 3 500) nomment des mobiles vivants à ces pas (`10v1`, `100v1`, `300v1`, avec 4 naissances par pas et une vie de 3 600 pas). Une ligne `demo.move` datée pendant les pas d'un `frame.step` (pas 3 010) bloque le rejeu en temps réel au pas 3 030, jusqu'à l'abandon de l'essai : constat ouvert, à traiter avec le constat (b) du point 6.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
