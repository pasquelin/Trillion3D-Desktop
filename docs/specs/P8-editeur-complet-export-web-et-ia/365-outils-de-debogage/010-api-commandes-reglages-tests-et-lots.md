# Outils de débogage — API, exécution, mémoire, commandes, réglages, stack, tests, écarts et lots

Index : [006-outils-de-debogage-sommaire-et-validation.md](006-outils-de-debogage-sommaire-et-validation.md)

## 4. API publique

Esquisses. Aucune générique dans une API publique entre crates (D14) : les registres prennent des
pointeurs de fonction.

```rust
// t3dd_debug_draw (couche 1)
pub struct DebugStamp { pub step: u64, pub track: u16, pub category: CategoryId, pub flags: u16 }
pub struct CategoryId(u16);
pub enum ShapeKind { Point, Segment, Polyline, Arrow, Axes, Circle, Arc, Sphere, Capsule,
                     Cylinder, Cone, Box, CameraFrame, Grid, Mesh, WorldText, ScreenText }
pub enum DepthMode { Tested, Always, Xray }
pub struct ShapeRecord { pub stamp: DebugStamp, pub kind: ShapeKind, pub color: Rgba8,
                         pub depth: DepthMode, pub steps: u32, pub entity: Option<EntityHandle>,
                         pub key: Option<u64>, pub params: ShapeParams }
pub fn category_enabled(id: CategoryId) -> bool;          // une lecture atomique Relaxed
// Macros : debug_draw!, debug_log!, debug_event!, debug_value! ; vides sans le module `debug`.

// t3dd_debug (module `debug`)
pub struct DebugViewDecl { pub name: &'static str, pub summary: &'static str,
                           pub categories: &'static [&'static str], pub panel: Option<&'static str>,
                           pub cost: AnnouncedCost, pub outputs: OutputPresence,
                           pub collect_every_steps: u32, pub scope: ViewScope,
                           pub collect: Option<fn(&StepView, &mut DebugWriter)> }
pub enum BreakCondition { Value(FieldPath, Compare), Structure(StructureEvent),
                          Event(EventName), Message(Level), Divergence(TrackPair),
                          Budget(BudgetKind, Micros), Step(u64) }
pub enum BreakAction { Pause, Mark, Capture }
pub struct ExamineWorld;            // copie isolée d'une piste, jamais la piste vivante
pub struct BranchId(u32);
pub enum ReplayError { Incompatible, Nondeterministic { step: u64 }, OutOfCapture, BranchNetworked }
```

Codes d'erreur : `debug.module_absent` (P1), `debug.category_unknown`, `debug.gpu_capture_unavailable`,
`debug.gpu_capture_empty`, `replay.incompatible`, `replay.nondeterministic`, `replay.out_of_capture`,
`replay.branch_networked`, `replay.examine_busy`, `inspect.field_unknown`, `inspect.read_only`,
`debug.break_condition_invalid`, `debug.device_unpaired`.

## 5. Modèle d'exécution

| Travail | Où | Quand | Règle |
|---------|----|-------|-------|
| écriture des formes, messages, valeurs | worker qui exécute le système | pendant le pas | tampon du worker, sans verrou |
| publication des tampons | nœud de publication de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | frontière du pas | un canal, même mécanisme que l'état affiché |
| tests des points d'arrêt | workers, une tâche par colonne changée | frontière du pas, après le dernier système | lit les marques de changement ; aucune écriture |
| messages des abonnés | fil de `link` | après publication | au plus un par pas et par abonné |
| compression des photos, écriture de la capture | famille `debug_capture` | en fond, à budget | perd une photo plutôt que d'attendre |
| monde d'examen, relecture rétroactive, lecture continue avant et arrière et caméra qui rejoue (§3.12.6), système fautif, divergence | famille `debug_examine` | à la demande | jamais dans le pas vivant ; plusieurs mondes sur une grosse machine |
| magasin persistant, primitives, texte | passe de débogage du graphe (012) | chaque image | lit la dernière publication ; écarts seulement |
| choix de l'objet au pixel | rendu, lecture différée | une image plus tard | aucune attente |
| flux de mesures | `t3dd_profiling`, puis fil de `link` ou de Tracy | continu | rien sans client ni anneau |
| capture de la carte | fil de rendu | image suivante | réponse différée |

Point de synchronisation : la frontière du pas, déjà là en P1. Ce design n'en ajoute aucun.

## 6. Mémoire

| Données | Disposition | Borne (réglage) | Quand rien ne change |
|---------|-------------|-----------------|----------------------|
| tampons de formes par worker | anneaux d'enregistrements de taille fixe | `debug.draw.worker_ring_bytes` | vides ; aucune passe |
| magasin persistant (carte) | un tableau par sorte de primitive, emplacements réutilisés | `debug.draw.persistent_max` | 0 octet monté |
| anneau de durée | seaux par pas d'échéance | `debug.draw.timed_max` | aucun parcours |
| tampon d'ajout des shaders | tampon de la carte, compteur atomique | `debug.draw.shader_max` | non lié si éteint |
| journal visuel en direct | blocs par pas, colonnes, index par (entité, catégorie) | `debug.log.ring_bytes` | aucun bloc écrit |
| capture après coup | groupes (photo complète + écarts), colonnes des pas | `replay.capture.memory_fraction`, `min_bytes`, `max_bytes` | actions vides, photo par écart presque vide |
| monde d'examen | une copie de piste par monde | `replay.examine_worlds_max` | aucun s'il n'est pas ouvert |
| branches | actions et empreintes de chaque branche ; capture partagée | `replay.branch.max` | — |
| abonnements | un état par abonné, dernier message | `inspect.subscribers_max` | aucun message |

Zéro allocation sur le chemin chaud : écriture d'une forme, test d'un point d'arrêt, envoi d'un abonné,
pas de la capture. Preuve : C-2 (§12.1). Toutes les mémoires sont réservées au chargement du module ou à
l'ouverture de l'outil, jamais dans un pas.

## 9. Surface de commande

Domaines possédés par le module `debug` (réservés par P1) : `debug`, `inspect`, `trace`, `replay`. Tous
les noms suivent la grammaire de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3, avec ses verbes seulement.

### 9.1 Dessin

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `debug.draw.category.list` | `filter?` | catégories : nom, état, couleur, coût annoncé et mesuré, formes du dernier pas, pertes | aucun | non | — |
| `debug.draw.read` | `track?`, `step?` (dernier par défaut), `categories?`, `entity?`, `zone?` | formes du pas en JSON | aucun | non | — |
| `debug.draw.clear` | `categories?` | nombre de formes retirées | vide les formes persistantes et à durée | non (débogage seulement) | `debug.draw_cleared` |
| `debug.draw.status` | — | octets montés, formes par sorte, pertes, temps de la passe | aucun | non | — |

Allumer une catégorie : `setting.set debug.draw.<catégorie>.enabled` (P1).

### 9.2 Journal visuel

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `debug.log.read` | `track?`, `from_step`, `to_step`, `entities?` ou `query?`, `categories?`, `level?`, `text?`, `zone?`, `limit?` | formes, messages, valeurs, événements dans l'ordre des pas ; pas recréés par relecture rétroactive marqués | peut ouvrir un monde d'examen | non | — |
| `debug.log.list_entities` | `from_step`, `to_step`, `categories?` | entités qui ont écrit, avec leurs plages de pas | aucun | non | — |
| `debug.log.filter.set` | `categories?`, `level?`, `zone?` | — | filtre de l'enregistrement en direct | non | — |
| `debug.log.export` | `path`, `from_step`, `to_step` | taille, pas écrits | écrit un fichier `t3dd.debug.rec.v1` en fond | non | `debug.log_exported` |
| `debug.log.clear` | — | octets rendus | vide l'anneau | non | — |

### 9.3 Vues

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `debug.view.list` | `filter?` | vues : nom, phrase, catégories, panneau, coût annoncé et mesuré, présence par sortie, état | aucun | non | — |
| `debug.view.enable`, `debug.view.disable` | `name`, `scope?` (entité, toutes, zone) | — | allume ou éteint les catégories et la collecte de la vue | non | `debug.view_changed` |
| `debug.view.reload` | — | vues de données relues, erreurs par ligne | relit `debug/*.toml` | non | `debug.view_changed` |
| `debug.output.list` | — | le tableau des sorties (§3.17) pour ce projet | aucun | non | — |
| `debug.selection.set` | `entity` ou `pixel` | l'entité choisie | change l'objet examiné par les vues à portée « choisie » | non | `debug.selection_changed` |
| `debug.free_camera.enable`, `debug.free_camera.disable` | `track?` | — | caméra libre de débogage ; la simulation ne change pas | non | — |

### 9.4 Inspection

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `inspect.entity.list` | `track?`, `name?`, `id?`, `component?`, `query?`, `limit?`, `after?` | entités, paginées | aucun | non | — |
| `inspect.get` | `track?`, `entity`, `components?` | composants et champs par réflexion, unités, bornes, marques | aucun | non | — |
| `inspect.subscribe` | `track?`, `entity` ou `query`, `fields?` | identifiant d'abonnement | messages groupés, au plus un par pas | non | `inspect.changed` |
| `inspect.unsubscribe` | `subscription` | — | arrête l'abonnement | non | — |
| `inspect.set` | `track?`, `entity`, `field`, `value`, `dry_run?` | valeur appliquée, pas | commande de jeu datée du pas ; annulable ; rejouée | non (annulable) | `inspect.changed` |
| `inspect.change.list` | `track?` | modifications faites en jeu depuis le lancement | aucun | non | — |
| `inspect.change.save` | `changes?` (toutes par défaut), `dry_run?` | transaction de scène créée | reporte dans le document de scène (P3b) | non (annulable dans l'éditeur) | `scene.changed` (P3b) |

### 9.5 Points d'arrêt

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `debug.break.add` | `condition`, `action?` (`pause` par défaut), `hits_before?`, `track?` | identifiant ; chemin de champ résolu | pose le point d'arrêt | non | — |
| `debug.break.list` | — | points d'arrêt, état, compte de passages, dernier pas touché | aucun | non | — |
| `debug.break.set` | `id`, `enabled?`, `condition?`, `action?` | — | change | non | — |
| `debug.break.remove` | `id` | — | retire | non | — |
| `debug.culprit.search` | `track?`, `step`, `condition` | le système fautif, l'ordre des systèmes du pas | resimule le pas dans un monde d'examen | non | — |

### 9.6 Temps, capture, enregistrement, branches

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `replay.timeline.read` | `track?`, `from_step?`, `to_step?` | pas gardés, photos, empreintes, marques (points d'arrêt, événements, corrections réseau), branches, pertes | aucun | non | — |
| `replay.examine.open` | `track`, `step` | monde d'examen au pas ; empreinte contrôlée | met la piste vivante en pause ; resimule | non | `replay.examine_opened` |
| `replay.examine.step` | `by` (entier, négatif admis) | nouveau pas | avance ou recule dans le monde d'examen | non | — |
| `replay.examine.close` | — | — | ferme le monde d'examen | non | — |
| `replay.resume` | `track`, `step`, `changes?`, `keep_branch?` (vrai par défaut), `dry_run?` | branche créée, nouveau pas de la piste | remplace l'état de la piste vivante par celui du pas, avec les changements | **oui** quand `keep_branch` est faux (marque `no_way_back` de P1) | `replay.branch_created` |
| `replay.branch.list` | `track?` | branches : pas de départ, changements, longueur | aucun | non | — |
| `replay.branch.diff` | `a`, `b`, `step?` | composants et champs qui diffèrent au pas | resimule si besoin | non | — |
| `replay.branch.restore` | `branch` | — | revient sur une branche gardée | non | `replay.branch_restored` |
| `replay.branch.remove` | `branch` | octets rendus | oublie une branche | **oui** | — |
| `replay.capture.status` | — | horizon gardé (pas, secondes), octets, pertes, dernière photo | aucun | non | — |
| `replay.capture.enable`, `replay.capture.disable` | — | — | allume ou éteint la capture | non | `replay.capture_changed` |
| `replay.capture.save` | `path?` | fichier, taille | écrit l'anneau en fond | non | `replay.capture_saved` |
| `replay.record.run`, `replay.record.stop` | `path`, `columns?` | fichier | enregistre une partie | non | `replay.record_stopped` |
| `replay.playback.run` | `path`, `until_step?`, `speed?` | — | rejoue une partie enregistrée sur une piste neuve | non | `replay.playback_finished` |
| `replay.playback.stop` | — | — | arrête le rejeu | non | — |

Pause, pas, reprise et ralenti restent les commandes de P1 : `frame.pause`, `frame.step`,
`frame.resume`, `frame.time_scale`.

### 9.7 Divergence

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `replay.divergence.search` | `a`, `b` (deux pistes liées, deux enregistrements, ou deux branches) | premier pas différent, composants, système fautif | resimule par dichotomie dans des mondes d'examen | non | `replay.divergence_found` |

### 9.8 Mesures et carte

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `trace.read` | `from_step`, `to_step`, `domains?`, `threads?` | zones, compteurs, tracés, marques, par pas | aucun | non | — |
| `trace.counter.list` | `domain?` | compteurs déclarés et leur dernière valeur | aucun | non | — |
| `trace.enable`, `trace.disable` | `domains?`, `sinks?` (`tracy`, `ring`, `link`) | — | allume ou éteint le flux | non | `trace.changed` |
| `trace.mark.add` | `name`, `track?` | pas marqué | pose un signet | non | — |
| `trace.region.run`, `trace.region.stop` | `name` | pas de début, de fin | ouvre ou ferme une région nommée | non | — |
| `trace.export` | `path`, `from_step?`, `to_step?`, `format` (`t3dd`, `perfetto`) | fichier | écrit en fond | non | `trace.exported` |
| `trace.gpu_capture.run` | `frames?` (1 par défaut), `path?` | fichier de l'outil de la plateforme | capture l'image suivante | non | `trace.gpu_capture_finished` |
| `trace.gpu_capture.status` | — | outil disponible, raison sinon | aucun | non | — |

### 9.8 bis Mémoire, impression des shaders, lecture continue

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `trace.memory.enable`, `trace.memory.disable` | `tags?` | — | allume ou éteint le suivi des allocations (fonctionnalité `alloc-trace`) | non | `trace.changed` |
| `trace.memory.read` | `step`, `group_by?` (`callstack`, `tag`, `asset`, `module`), `limit?` | allocations vivantes au pas, groupées ; piles résolues | aucun | non | — |
| `trace.memory.diff` | `a`, `b`, `group_by?` | nées, libérées, solde par groupe entre deux pas | aucun | non | — |
| `trace.memory.leaks` | `from_step`, `to_step`, `idle_marks?` (signets d'état au repos) | groupes nés dans la plage et vivants après chaque marque de repos | aucun | non | — |
| `debug.shader_print.read` | `frame?` (dernière par défaut), `categories?` | enregistrements des shaders de l'image, avec pixel, pas, valeurs | aucun | non | — |
| `debug.shader_print.filter.set` | `mode` (`cursor`, `rect`, `thread`, `entity`), paramètres | — | change le filtre | non | — |
| `replay.examine.run` | `direction` (`forward`, `backward`), `speed?` | — | lecture continue dans le monde d'examen | non | `replay.examine_moved` (un par pas montré, regroupé pour `link`) |
| `replay.examine.stop` | — | pas courant | arrête la lecture | non | — |

### 9.9 Appareils du créateur

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `debug.device.add` | `code` (montré sur l'appareil), `grants` | appareil, jeton à portées | appaire l'appareil ; ouvre `link` à distance pour lui | non | `debug.device_added` |
| `debug.device.list` | — | appareils, portées, état, débit | aucun | non | — |
| `debug.device.remove` | `device` | — | retire le jeton | non | `debug.device_removed` |

### 9.10 Événements

`debug.draw_cleared`, `debug.view_changed`, `debug.selection_changed`, `debug.break_hit` (pas, piste,
entité, ancienne et nouvelle valeur, point d'arrêt), `debug.log_exported`, `debug.device_added`,
`debug.device_removed`, `inspect.changed`, `replay.examine_opened`, `replay.examine_moved`, `replay.branch_created`,
`replay.branch_restored`, `replay.capture_changed`, `replay.capture_saved`, `replay.record_stopped`,
`replay.playback_finished`, `replay.divergence_found`, `trace.changed`, `trace.exported`,
`trace.gpu_capture_finished`. Tous passent par `link` (PIL-12) ; un client absent ne coûte rien
(PIL-10).

### Réglages

Aucun réglage `debug.*`, `inspect.*`, `trace.*`, `replay.*` n'est `simulation` (règle de P1). Les défauts
marqués « à mesurer » se fixent par le banc nommé avant la fin du lot (`EX-25`).

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `debug.draw.<catégorie>.enabled` | booléen | faux (règle de P1) | — | — | utilisateur | immédiat | — |
| `debug.draw.<catégorie>.color` | couleur | déclarée par la catégorie | — | RGBA | utilisateur | immédiat | — |
| `debug.draw.<catégorie>.scale` | réel | 1,0 | 0,1 à 10 | facteur | utilisateur | immédiat | — |
| `debug.draw.enabled` | booléen | vrai (le module pris, les catégories décident) | — | — | utilisateur | immédiat | — |
| `debug.draw.worker_ring_bytes` | entier | 256 Kio par worker, à mesurer (`bench/debogage-dessin`) | 16 Kio à 16 Mio | octets | projet | rechargement | — |
| `debug.draw.persistent_max` | entier | 262 144, à mesurer | 1 024 à 16 777 216 | formes | projet | rechargement | — |
| `debug.draw.timed_max` | entier | 65 536, à mesurer | 1 024 à 4 194 304 | formes | projet | rechargement | — |
| `debug.draw.shader_max` | entier | 65 536, à mesurer | 0 à 4 194 304 | formes | projet | rechargement | — |
| `debug.draw.line_width_px` | réel | 1,5 | 0,5 à 16 | pixels | utilisateur | immédiat | — |
| `debug.draw.xray_opacity` | réel | 0,35 | 0 à 1 | fraction | utilisateur | immédiat | — |
| `debug.log.ring_bytes` | entier | 64 Mio, à mesurer (`bench/debogage-journal`) | 1 Mio à 4 Gio | octets | projet | rechargement | — |
| `debug.log.owner.<type>` | nom de type | aucun (l'entité elle-même) | type réfléchi | — | projet | immédiat | — |
| `debug.view.data_folder` | chemin | `debug/` du projet | — | — | projet | rechargement | — |
| `inspect.subscribers_max` | entier | 64 | 1 à 4 096 | abonnés | projet | rechargement | — |
| `inspect.message_max_bytes` | entier | 256 Kio | 4 Kio à 16 Mio | octets | projet | immédiat | — |
| `debug.break.max` | entier | 256 | 1 à 65 536 | points | projet | rechargement | — |
| `replay.capture.enabled` | booléen | **vrai en développement, faux en test** (DEC-364) ; absent en production | — | — | projet, par sortie | immédiat | — |
| `replay.capture.memory_fraction` | réel | 0,05, à mesurer (`bench/debogage-capture`) | 0,005 à 0,5 | part de `memory.total_bytes` | plateforme | rechargement | — |
| `replay.capture.min_bytes` | entier | 128 Mio | 16 Mio à 64 Gio | octets | plateforme | rechargement | — |
| `replay.capture.max_bytes` | entier | 4 Gio | 16 Mio à 64 Gio | octets | plateforme | rechargement | — |
| `replay.capture.web_max_bytes` | entier | 256 Mio | 16 Mio à 2 Gio | octets | plateforme (navigateur) | rechargement | — |
| `replay.capture.photo_every_steps` | entier | une seconde de pas (cadence lue), à mesurer (`bench/debogage-retour`) | 1 à 100 000 | pas | projet | immédiat | — |
| `replay.capture.full_photo_every` | entier | 10, à mesurer | 1 à 1 000 | photos | projet | immédiat | — |
| `replay.capture.save_on_crash` | booléen | vrai en développement | — | — | utilisateur | immédiat | — |
| `replay.fingerprint_every_steps` | entier | 60, à mesurer | 1 à 100 000 | pas | projet | immédiat | — |
| `replay.examine_worlds_max` | entier | règle lue sur le matériel : cœurs libres ÷ 4, au moins 1 | 1 à 64 | mondes | plateforme | rechargement | — |
| `replay.branch.max` | entier | 8 | 0 à 256 | branches | projet | immédiat | — |
| `trace.sinks` | liste | `tracy` en développement ; vide en test | `tracy`, `ring`, `link` | — | projet, par sortie | immédiat | — |
| `trace.ring_bytes` | entier | 32 Mio, à mesurer | 1 Mio à 4 Gio | octets | projet | rechargement | — |
| `profiling.minimal_counters.enabled` | booléen | faux (DEC-144) ; socle, présent en production | — | — | projet | immédiat | — |
| `debug.overlay.open_gesture.gamepad` | geste | deux boutons d'épaule tenus 1 s | geste valide | — | utilisateur | immédiat | — |
| `debug.overlay.open_gesture.touch` | geste | appui long à trois doigts, 1 s | geste valide | — | utilisateur | immédiat | — |
| `debug.overlay.open_gesture.keyboard` | touche | une touche libre du projet | touche valide | — | utilisateur | immédiat | — |
| `debug.overlay.scale` | réel | échelle de l'interface en jeu (016) | 0,5 à 4 | facteur | utilisateur | immédiat | — |
| `trace.memory.enabled` | booléen | faux | — | — | projet | immédiat | — |
| `trace.memory.callstack_sample_every` | entier | 64, à mesurer (`bench/debogage-memoire`) | 1 à 1 000 000 | allocations | projet | immédiat | — |
| `trace.memory.callstack_depth` | entier | 16 | 0 à 62 (plafond de Tracy) | cadres | projet | immédiat | — |
| `trace.memory.ring_bytes` | entier | 128 Mio, à mesurer | 1 Mio à 16 Gio | octets | projet | rechargement | — |
| `debug.shader_print.enabled` | booléen | faux | — | — | utilisateur | immédiat | — |
| `debug.shader_print.max_records` | entier | 4 096, à mesurer (`bench/debogage-impression-shaders`) | 64 à 1 048 576 | enregistrements | projet | rechargement | — |
| `debug.shader_print.filter` | choix | `cursor` | `cursor`, `rect`, `thread`, `entity` | — | utilisateur | immédiat | — |
| `replay.playback.speed` | réel | 1,0 | 1/16 à 16 | facteur de la cadence | utilisateur | immédiat | — |
| `replay.camera` | choix | `recorded` | `recorded`, `free`, `follow` | — | utilisateur | immédiat | — |
| `replay.playback.audio` | booléen | faux (muet) | — | — | utilisateur | immédiat | — |
| `replay.examine.reverse_cache_steps` | entier | `replay.capture.photo_every_steps` (une tranche) | 1 à 100 000 | pas | plateforme | rechargement | — |
| `debug.device.max_bytes_per_s` | entier | 4 Mo/s, à mesurer | 64 Ko/s à 1 Go/s | octets par seconde | projet | immédiat | — |
| `debug.device.pair_code_digits` | entier | 6 | 6 à 12 | chiffres | projet | immédiat | — |
| `debug.device.pair_code_lifetime_s` | entier | 120 | 30 à 600 | secondes | projet | immédiat | — |

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| taille de `DebugStamp` | 16 octets | format : la lecture d'un fichier ancien en dépend |
| nom et version du format | `t3dd.debug.rec.v1` | format |
| numéros de champ du protobuf Perfetto | ceux du schéma de Perfetto | format d'un tiers |
| nombre de bits du jeu des catégories | 65 536 places | format : `CategoryId` est un `u16` |

## 10. Stack et dépendances

### 10.1 Bibliothèques

Aucune dépendance tierce nouvelle. Le protobuf de Perfetto s'écrit à la main (quelques messages) : une
bibliothèque de protobuf coûterait une génération de code pour un export.

| Besoin du moteur (et le chantier où il arrive) | Candidate A | Candidate B | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------|-------------|-----------------------------------------------|
| compression rapide en mémoire des photos (P8) | `lz4_flex` (déjà admise, 014) : offert | `zstd` niveau bas : offert, plus lent | — |
| compression des fichiers (P8) | couche `zstd` de 017 : offert | `ruzstd` (décodage) : offert | — |
| lecteur de profil | Tracy (P0) : offert | Perfetto (export) : offert | — |
| visionneur de journal visuel | à nous (DEC-144) | visionneur tiers : rejeté comme dépendance (§11) | panneau de l'éditeur |

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `lz4_flex` | 0.14.2 (014) | `std`, `safe-encode`, `safe-decode`, `checked-decode` | MIT | aucune | admise (déjà) |
| couche `zstd` de 017 | celle de 017 | celle de 017 | BSD-3-Clause (choix de la double licence) | celles de 017 | admise par 017 |

### 10.2 Frontières non Rust

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| `t3dd_debug_gpu_capture` | API dans l'application de RenderDoc (chargée si présente) ; bibliothèque de capture de PIX (chargée si présente) ; `MTLCaptureManager` par la couche Metal du moteur | 2026-12-19 : documentation de RenderDoc (https://renderdoc.org/docs/in_application_api.html) ; documentation de Metal (https://developer.apple.com/documentation/metal/mtlcapturemanager.md) ; aucune crate sûre ne charge RenderDoc ni PIX | l'API de RenderDoc est une table de pointeurs C obtenue par une fonction exportée ; aucun appel sans `unsafe` n'existe ; Metal passe déjà par la crate-frontière de la carte (P2), sans `unsafe` neuf | `RENDERDOC_GetAPI`, `StartFrameCapture`, `EndFrameCapture` ; capture de PIX ; démarrage et arrêt de la capture Metal par la crate de P2 |

Aucune bibliothèque de RenderDoc ni de PIX n'est liée ni livrée : on la charge seulement si elle est déjà
présente. La licence de RenderDoc est à relire au lot (§13.3).

## 12. Plan de tests et de mesures

### 12.1 Tests

| Test | Ce qu'il prouve |
|------|-----------------|
| `debug_tools_change_nothing` (P1, étendu) | une partie avec toutes les catégories, vues, abonnements, points d'arrêt en `mark`, capture et profil allumés donne les mêmes empreintes qu'éteints |
| `debug_off_costs_nothing` | module pris, tout éteint : aucune passe, aucun fil, aucun bloc ; une lecture atomique par appel |
| `project.module.check_presence` | production : aucun symbole du module `debug` |
| `debug_draw_allocates_nothing`, `capture_ring_allocates_nothing`, `breakpoint_test_allocates_nothing`, `watch_allocates_nothing` | C-2 sur les chemins chauds |
| `idle_persistent_shapes_cost_nothing` | 100 000 formes persistantes immobiles : 0 octet monté par image |
| `draw_without_category_refused` | un appel sans catégorie ne compile pas (essai de compilation) |
| `shape_record_layout` | couleur 32 bits, tailles `f32`, positions `f64` |
| `debug_record_roundtrip` | un enregistrement écrit puis relu redonne les mêmes blocs |
| `stamp_is_step_and_track` | toute donnée porte pas et piste ; deux pas en pause ne se mêlent pas |
| `resume_from_past_step_is_exact` | reprise sans changement au pas k : mêmes empreintes que la partie d'origine jusqu'à la fin |
| `goto_state_equals_live_state` | l'état du monde d'examen au pas k égale l'état vivant gardé au pas k |
| `retroactive_shapes_equal_live_shapes` | formes recréées après coup = formes de la partie allumée, octet pour octet |
| `breakpoint_on_value_stops_at_boundary` | arrêt au pas exact du changement |
| `breakpoints_scale_with_changes` | coût proportionnel aux colonnes changées, pas aux entités |
| `culprit_is_the_writing_system` | le système fautif est celui qui écrit, sur un cas construit |
| `divergence_found_at_exact_step` | deux mondes rendus différents au pas k : le pas k est trouvé |
| `watch_silent_when_nothing_changes` | aucun message d'abonné quand rien ne change |
| `slow_motion_keeps_fingerprints` | ralenti et pas à pas : mêmes empreintes |
| `capture_respects_memory_bound` | la capture ne dépasse jamais sa borne ; pertes comptées |
| `capture_write_never_blocks_a_step` | écriture sur disque lente : aucun pas retardé |
| `paused_game_keeps_editor_live` | point d'arrêt touché : l'éditeur répond |
| `pick_costs_constant` | choix au pixel : coût indépendant du nombre d'entités |
| `data_view_needs_no_engine_build` | une vue de données s'ajoute sans recompiler le moteur |
| `data_category_reload_keeps_state` | rechargement d'une vue de données en marche |
| `overlay_driven_by_gamepad`, `overlay_driven_by_touch` | la surimpression se pilote sans clavier |
| `remote_link_refuses_without_token` | un appareil non appairé est refusé |
| `debug_never_uses_game_channel` | aucune donnée de débogage sur le canal de jeu |
| `live_allocations_at_step` | les allocations vivantes au pas k sont exactement celles nées avant et non libérées |
| `memory_diff_matches_counters` | l'écart entre deux pas égale l'écart des compteurs par étiquette de P1 |
| `leak_found_by_idle_marks` | une fuite construite est trouvée, avec sa pile |
| `arena_reset_discards_in_one_record` | une arène remise à zéro produit un seul enregistrement |
| `alloc_trace_absent_without_feature` | sans `alloc-trace`, aucune opération ajoutée sur une allocation (règle de P1 gardée) |
| `shader_print_cursor_only` | filtre au pixel : un seul pixel écrit |
| `shader_print_never_waits` | la lecture arrive une image plus tard ; aucune attente de la carte |
| `shader_print_absent_in_production` | la variante livrée des shaders n'a pas la fonction |
| `reverse_playback_equals_forward_states` | les états montrés à rebours égalent ceux de la lecture avant |
| `recorded_camera_replays_exactly` | la caméra `recorded` montre les mêmes vues que la partie |
| `perfetto_export_opens` | le fichier exporté se lit par le processeur de traces de Perfetto (outil d'essai, hors du livré) |
| `gpu_capture_on_metal` | capture par commande sur la machine de mesure ; fichier non vide |
| `test_output_has_debug_tools` | sortie « test » : outils présents, éteints au lancement, sur chaque plateforme construite |
| `family_never_slows_the_step` (familles `debug_capture`, `debug_examine`) | le pas ne ralentit jamais |
| test de parité (PIL-11) | chaque vue, chaque panneau, chaque geste de la surimpression a sa commande |

### 12.2 Bancs

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-5 coût éteint | appels de dessin par seconde, module pris, tout éteint, contre module absent | `bench/debogage-eteint` | écart sous le bruit du banc |
| dessin | 100 000 formes persistantes immobiles, puis 10 % qui bougent ; 10 000 formes d'un pas ; 1, 4, 16 workers ; octets montés, temps processeur, temps carte | `bench/debogage-dessin` | 0 octet monté immobile ; coût linéaire en formes changées |
| capsule | 10 000 capsules : une primitive contre segments (modèle en segments recréé dans le banc, 16 côtés) | `bench/debogage-dessin` | moins de temps carte et d'octets que le modèle en segments |
| journal visuel | 1 000 entités, 10 formes et 2 messages par pas, 60 s ; mémoire, lecture « dernière valeur au pas k » | `bench/debogage-journal` | lecture d'un pas sous 1 ms (à mesurer) |
| capture après coup | coût par pas (actions, photo, compression), mémoire pour 60 s, sur trois tailles de monde | `bench/debogage-capture` | aucun pas retardé ; défauts de `replay.capture.*` fixés |
| retour dans le temps | durée de `replay.examine.open` à 1 s, 10 s, 60 s en arrière ; reprise | `bench/debogage-retour` | moins d'une seconde pour 60 s (cible à confirmer par le banc) |
| inspection | 64 abonnés sur 10 000 entités ; latence de `inspect.changed` | `bench/commandes-latence` étendu | au plus un message par pas et par abonné ; aucun pas retardé |
| points d'arrêt | 256 points d'arrêt, 1 % des entités changent par pas | `bench/debogage-arrets` | coût proportionnel aux changements |
| mémoire | 1 million d'allocations par seconde ; suivi éteint, allumé sans pile, avec pile échantillonnée à 1/64 et 1/1 | `bench/debogage-memoire` | éteint : sous le bruit ; défauts fixés |
| impression des shaders | plein écran, filtre au pixel contre filtre éteint | `bench/debogage-impression-shaders` | écart sous le bruit ; aucune attente |
| lecture arrière | vitesse tenue à 1×, 4×, 16× pour trois tailles de monde | `bench/debogage-retour` | vitesse tenue ou baisse dite |
| profil | zone vide avec et sans client Tracy, avec l'anneau | banc de P0 étendu | publié tel que mesuré |

Machine de mesure : MacBook Pro M2 Max, Metal. Les autres plateformes : conçues sans être mesurées.
Chaque chiffre vient d'un banc de `bench/` avec machine, commande et commit.

### 12.3 Exemple livré

`examples/p8-debogage` : lance un jeu court, pose un point d'arrêt sur une valeur, attend l'arrêt, ouvre
le pas précédent, allume une catégorie après coup, lit les formes en JSON, reprend avec un changement,
compare les deux branches. Tout par commandes, sans fenêtre.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

Aucun écart aux règles. Aucune technique MUST non appliquée.

### 13.2 Risques

| Risque | Effet | Moyen de le lever |
|--------|-------|-------------------|
| une source non déterministe échappe au relevé | retour dans le temps faux | contrôle d'empreinte à chaque saut (`replay.nondeterministic`) ; essai de déterminisme de P1 |
| photo trop lourde pour un grand monde | horizon court | photo par écart ; borne déclarée ; horizon dit par `replay.capture.status` ; `bench/debogage-capture` |
| brevets sur photos et réexécution | blocage du lot | lecture par le conseil des brevets (DEC-332) **avant** le lot `outils-de-debogage-capture-et-retour` |
| capture Metal vide (forum d'Apple) | capture inutile | erreur dite `debug.gpu_capture_empty` ; essai sur la machine de mesure |
| le code du projet garde un état hors du monde (statique) | reprise fausse | règle de 029 : aucun état de jeu hors de l'ECS ; l'empreinte le détecte |
| monde d'examen trop gros pour une petite machine | examen impossible | un seul monde ; refus dit `replay.examine_busy` ; jamais au prix du jeu vivant |

### 13.3 Ce qui n'a pas pu être vérifié

- La licence de RenderDoc et la capture par programme de PIX.
- Le contenu d'une démonstration publique de débogage daté et d'une présentation de la GDC 2013.
- Les revendications des brevets cités et leur échéance.
- Le coût réel d'un dessin de débogage en Rust : aucun chiffre publié ; le banc le donne.
- L'outil de capture des consoles PlayStation : documentation non publique.

### 13.4 Questions pour le mainteneur

Elles ne bloquent pas : chaque recommandation est prise par défaut jusqu'à sa réponse (DEC-090).

1. **La branche abandonnée par une reprise se garde-t-elle par défaut ?** Recommandation : **oui**, dans
   la borne de la capture (`keep_branch` vrai, 8 branches au plus). Autre choix : non, la reprise efface
   le futur (moins de mémoire, mais une erreur ne se défait plus).
   Tranché le 2026-12-19 (DEC-367) : oui, la branche abandonnée se garde par défaut.
2. **La capture s'écrit-elle seule sur disque quand le jeu plante, en développement ?** Recommandation :
   **oui** (`replay.capture.save_on_crash` vrai en développement). Autre choix : non, l'écriture reste
   un geste (aucune écriture sans accord).
   Tranché le 2026-12-19 (DEC-367) : oui, la capture s'écrit seule sur le disque au plantage, en développement.

### 13.5 Demandes aux autres designs

| Design | Demande | Pourquoi |
|--------|---------|----------|
| `007-commandes-et-pilotage` | lever le refus de `link` hors de la machine pour un appareil appairé, par jeton à portées ; même protocole `t3dd.link.v1` | §3.18.2 (DEC-364) |
| `002-boucle-d-image` | admettre que `replay.resume` remplace l'état d'une piste au nœud S2, comme `frame.rollback.restore` | §3.12.2 |
| `012-graphe-de-rendu` | une passe « débogage » après la composition, avant l'interface, absente quand rien n'est allumé | §3.3.6 |
| `001-socle` (`t3dd_alloc`) | un point d'écoute des allocations, compilé seulement avec la fonctionnalité de développement `alloc-trace` ; un enregistrement pour la remise à zéro d'une arène ; une portée d'asset | §3.15.1 ; la règle « aucune opération ajoutée » reste vraie sans la fonctionnalité |
| `013-shaders-et-pipelines` | une variante « débogage » des shaders du moteur avec `debug_print`, et la variante livrée sans | §3.3.7 |
| 019 animation, 026 particules | dire quelles poses et quelles particules de présentation sont des fonctions pures de l'état et du pas | §3.12.6 |
| 016 interface en jeu | composants et navigation à la manette et au toucher pour `debug_overlay` ; atlas de texte pour le texte dans le monde | §3.18.1, §3.3.1 |
| 028 réseau | transport QUIC et WebTransport pour `link` à distance ; marques de corrections lisibles par la frise | §3.18.2, §3.14 |
| 029 code de jeu | macros de dessin et de journal visuel dans le code du projet ; aucun état de jeu hors de l'ECS | §3.5, §13.2 |
| éditeur de P8 | brancher le mode Play sur `link` pour ces outils | §3.6.1 |

## 14. Découpage en lots

Chaque lot commence par le nom court de la spec. Chaque lot vit dans son arbre et sur sa branche
(DEC-062). Deux lots ne possèdent jamais le même fichier.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `outils-de-debogage-donnees-et-dessin` | `t3dd_debug_draw` : enregistrements, macros, jeu de bits, tampons par worker, publication au pas ; squelette du module `debug` ; commandes §9.1 | `crates/t3dd_debug_draw/**`, `crates/t3dd_debug/src/{lib,module,draw}.rs` | P1 validé et livré | `debug_off_costs_nothing`, `draw_without_category_refused`, `debug_draw_allocates_nothing`, `bench/debogage-eteint` |
| `outils-de-debogage-passe-de-dessin` | `t3dd_debug_render` : passe, magasin persistant, anneau de durée, primitives au pixel, tampon d'ajout des shaders, texte, impression des shaders (§3.3.7) | `crates/t3dd_debug_render/**`, `bench/debogage-dessin/**`, `bench/debogage-impression-shaders/**` | `outils-de-debogage-donnees-et-dessin` ; 012 ; texte de 016 | `idle_persistent_shapes_cost_nothing`, `bench/debogage-dessin` publié |
| `outils-de-debogage-journal-et-vues` | journal visuel (anneau, index, lecture), catalogue des vues, vues de données, commandes §9.2 et §9.3 | `crates/t3dd_debug/src/{log,views,data_views}.rs`, `bench/debogage-journal/**` | `outils-de-debogage-donnees-et-dessin` | `data_view_needs_no_engine_build`, `bench/debogage-journal` |
| `outils-de-debogage-inspection-et-arrets` | abonnements, `inspect.*`, modification datée, report dans la scène, points d'arrêt, choix de l'objet | `crates/t3dd_debug/src/{inspect,breakpoints,selection}.rs`, `bench/debogage-arrets/**` | `outils-de-debogage-journal-et-vues` ; `StepView` (DEC-364) | `breakpoint_on_value_stops_at_boundary`, `watch_silent_when_nothing_changes`, `pick_costs_constant` |
| `outils-de-debogage-capture-et-retour` | format `t3dd.debug.rec.v1`, capture après coup, enregistrement et rejeu de partie, monde d'examen, reprise, branches, relecture rétroactive, système fautif, divergence | `crates/t3dd_debug/src/{record,capture,examine,branches,divergence}.rs`, `bench/debogage-capture/**`, `bench/debogage-retour/**` | `outils-de-debogage-inspection-et-arrets` ; **avis du conseil des brevets** | `resume_from_past_step_is_exact`, `retroactive_shapes_equal_live_shapes`, `divergence_found_at_exact_step`, bancs publiés |
| `outils-de-debogage-mesures` | pas dans le flux de mesures, anneau, `trace.*`, export Perfetto, pistes de Chrome DevTools, capture de la carte (crate-frontière) | `crates/t3dd_debug/src/trace.rs`, `crates/t3dd_debug_gpu_capture/**` ; ligne partagée dans `t3dd_profiling` (pas, marques) | `outils-de-debogage-donnees-et-dessin` ; dossier `unsafe` fait (DEC-083, DEC-086) | `perfetto_export_opens`, `gpu_capture_on_metal` |
| `outils-de-debogage-memoire` | point d'écoute `alloc-trace` (demande au socle), suivi échantillonné, portées d'asset, `trace.memory.*`, envoi vers Tracy par réserves nommées | `crates/t3dd_debug/src/memory.rs`, `bench/debogage-memoire/**` ; ligne partagée de `t3dd_alloc` (demande §13.5) | `outils-de-debogage-mesures` | `live_allocations_at_step`, `leak_found_by_idle_marks`, `alloc_trace_absent_without_feature` |
| `outils-de-debogage-surimpression` | module `debug_overlay` : menu circulaire, gestes, manette, toucher, clavier | `crates/t3dd_debug_overlay/**` | `outils-de-debogage-inspection-et-arrets` ; 016 | `overlay_driven_by_gamepad`, `overlay_driven_by_touch`, parité |
| `outils-de-debogage-distant` | appairage, jeton à portées, `link` par QUIC et WebTransport, sortie « test » au navigateur | `crates/t3dd_debug/src/device.rs` ; lignes partagées de `link` (demande §13.5) | `outils-de-debogage-capture-et-retour` ; 028 | `remote_link_refuses_without_token`, `test_output_has_debug_tools` (navigateur) |
| `outils-de-debogage-editeur` | panneaux de l'éditeur : menu, frise, journal visuel, inspecteur du jeu, points d'arrêt, branches, divergence, profil, appareils | `crates/t3dd_editor/src/debug/**` | lots ci-dessus ; mode Play de l'éditeur de P8 | `paused_game_keeps_editor_live`, parité, comparaison à la spec par le conducteur (DEC-260) |

Ordre : données et dessin, puis passe de dessin et journal en parallèle, puis inspection, puis capture et
retour ; mesures en parallèle dès le premier lot ; surimpression, distant et éditeur à la fin.

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Éditeur, vue 3D

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Résumé de l'objet choisi** | montrer ses mesures à l'écran avec la caméra de débogage | non | personne | oui | tout | spec 365 (issue 331) |
| **Statistiques dans la vue** | montrer les mesures choisies dans la vue, et les garder à la réouverture | non | personne | oui | code présent selon l'issue ; `debug_panel.visible` vaut `true` aujourd'hui, donc l'éditeur neuf montre les mesures : il doit partir à « non » ; pas de choix par vue | spec 365 (issue 331) |

### Éditeur, filtres d'affichage de la vue

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Boîtes** | montrer la boîte de chaque objet choisi | cachées | personne | oui | tout | spec 365, 027 (issue 332) |
| **Collision** | montrer les formes de collision | cachées | personne | oui | tout | spec 365, 027 (issue 332) |
| **Masses et liens physiques** | montrer masses, liens et masques de matière physique | cachés | personne | oui | tout | spec 365, 027 (issue 332) |
| **Messages de débogage** | montrer les textes et dessins de débogage à l'écran | montrés | personne | oui | tout | spec 365 (issue 332) |
| **Vues de données de l'image** | montrer mouvement, réemploi, flou, plage de lumière ou pile d'effets | éteintes | personne | oui | tout | spec 365, 032 (issue 332) |
| **Vues de contrôle de la lumière** | montrer sondes, champs de distance, tris et motifs de lumière | éteintes | personne | oui | tout | spec 365, 022 (issue 332) |
| **Vues de contrôle du ciel** | montrer les tables du ciel, les nuages et la brume locale | éteintes | personne | oui | tout | spec 365 (issue 332) |
| **Vues de contrôle des formes** | montrer groupes, arêtes, grands sommets, mises à jour et arbres | éteintes | personne | oui | tout | spec 365, 014 (issue 332) |
| **Vues de contrôle des textures** | montrer pages présentes, manquantes et densités | éteintes | personne | oui | tout | spec 365, 031 (issue 332) |

### Éditeur, préférences

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Surveillance de la vitesse** | signaler une lenteur de l'éditeur et sa cause | oui | personne | oui | tout | spec 365 (issue 333) |

### Essai du jeu dans l'éditeur

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Avertissements remontés** | montrer après l'essai les avertissements du jeu | non | personne | oui | tout | spec 365 (issue 335) |
| **Journal vidé à chaque essai** | vider le journal au départ d'un essai | non | personne | oui | tout | spec 365 (issue 335) |
| **Enregistrement dès le départ** | enregistrer pour revenir en arrière dans les outils | non | personne | oui | tout | spec 365 (issue 335) |

### Journal, console et rapports de panne

**But (issue 336), à prouver par un essai** : La personne lit ce que fait le moteur et choisit ce qui part après une panne. Rien ne part sans son accord.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Heure dans le journal** | choisir aucune heure, heure locale, heure universelle ou temps écoulé | heure locale | personne | oui | code présent selon l'issue ; tout le réglage : seul le temps écoulé existe ; heure locale et universelle à écrire | spec 365 (issue 336) |
| **Couleurs du journal** | colorer la ligne, la catégorie ou rien | catégorie | personne | oui | couleurs présentes, choix fixe | spec 365 (issue 336) |
| **Taille du texte du journal** | choisir la taille | celle de l'éditeur | personne | oui | `controls.text.size_*` règle toute l'interface, pas le journal seul | spec 365 (issue 336) |
| **Retour à la ligne** | couper une longue ligne ou la laisser défiler | défiler | personne | oui | lignes coupées, choix fixe | spec 365 (issue 336) |
| **Touche du journal** | ouvrir le tiroir du journal par la touche de console | oui | personne | oui | tiroir présent ; aucune touche de console trouvée | spec 365 (issue 336) |
| **Erreurs du code dans la liste des messages** | montrer aussi les contrôles échoués | oui | personne | oui | tout | spec 365 (issue 336) |
| **Longueur de l'historique** | choisir le nombre de lignes gardées | 1024 | personne | oui | tout | spec 365 (issue 336) |
| **Aide à la frappe** | proposer commandes, réglages et scènes, avec leur aide | oui | personne | oui | tout | spec 365 (issue 336) |
| **Couleurs et fond de la console** | choisir couleurs et opacité | charte | personne, projet | oui | tout | spec 365 (issue 336) |
| **Enregistrement dessiné** | garder les dessins du jeu et défiler dans le temps | non | personne | oui | tout | spec 365 (issue 336) |
| **Affichage de ce journal** | choisir filtres, courbes et distance de caméra | livrés | personne | oui | tout | spec 365 (issue 336) |
| **Texte de la personne** | borner la longueur du commentaire | 4000 signes | projet | oui | tout | spec 365 (issue 336) |
| **Journal joint au rapport** | joindre le journal, et laisser la personne le retirer | oui | projet, personne | oui | tout | spec 365, 023 (issue 336) |
| **Envoi sans demander** | envoyer tout seul après un premier accord | non | personne | oui | tout | spec 365, 023 (issue 336) |
| **Adresse des rapports** | choisir l'adresse qui reçoit les rapports, et la montrer | aucune | projet | oui | tout | spec 365, 023 (issue 336) |
| **Fermer sans envoyer** | laisser la personne fermer sans rien envoyer | oui | projet | oui | tout | spec 365 (issue 336) |
| **Copier le rapport** | laisser copier les fichiers du rapport | oui | projet | oui | tout | spec 365 (issue 336) |
| **Relancer après une panne** | proposer de relancer le jeu | oui | projet | oui | tout | spec 365 (issue 336) |
| **Temps laissé au rapport** | borner le temps d'écriture d'un rapport | 60 s | projet | oui | tout | spec 365 (issue 336) |

### Travail en équipe

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Mesures partagées** | envoyer les mesures de toutes les machines à une adresse | aucune | projet | oui | tout | spec 365 (issue 337) |

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Contrôle des textures de lumière** | choisir couleurs et densité des vues de contrôle | livrées | personne | oui | tout | spec 365 (issue 338) |
| **Blocage détecté** | choisir le délai avant de signaler une image bloquée ou un arrêt | 30 s | projet, plateforme | oui | tout | spec 365 (issue 338) |
| **Messages sur l'image** | montrer les messages de débogage, leur durée et leur place | montrés en essai | projet | oui | tout | spec 365 (issue 338) |
| **Journal du jeu au départ** | allumer le journal dessiné et celui des personnages | éteints | projet | oui | tout | spec 365 (issue 338) |
| **Fermeture propre d'une session distante** | garder le journal d'une session distante | oui | personne | oui | tout | (issue 338) |

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Panne graphique suivie** | garder les traces d'une panne de la carte | non | personne | non : lu au lancement | tout | spec 365 (issue 340) |
| **Outil de capture d'image** | lancer un outil de capture graphique avec le programme | aucun | personne | non : lu au lancement | tout | spec 365 (issue 340) |
| **Panne au lancement** | éteindre le rapport de panne ou garder toute la mémoire | rapport court | personne | non : lu au lancement | tout | spec 365 (issue 340) |
| **Attente d'un outil de débogage** | attendre qu'un outil soit relié | non | personne | non : lu au lancement | code présent selon l'issue ; tout le réglage : pas d'attente d'un outil | spec 365 (issue 340) |
| **Blocages au lancement** | chercher les blocages et choisir leur délai | oui | personne | non : lu au lancement | tout | spec 365 (issue 340) |
| **Essais automatiques** | choisir les essais, les répéter et choisir le dossier du rapport | aucun | personne | non : lu au lancement | tout | (issue 340) |
| **Physique au lancement** | garder l'état de la physique pour revenir en arrière | non | personne | non : lu au lancement | tout | spec 365 (issue 340) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Suivi d'une panne de carte graphique** | garder les traces des dernières étapes | non | projet, personne | oui | tout | spec 365, 010 (issue 341) |
| **Essais du rendu** | allumer une panne, un retard ou un contrôle exprès | éteints | personne | oui | tout | spec 365 (issue 341) |
| **Capture des ressources d'une image** | choisir passes, formats et dossier | à la demande | personne | oui | tout | spec 365 (issue 341) |
| **Nombres et formes écrits par un shader** | choisir taille, place et nombre de lignes | éteints | personne | oui | tout | spec 365 (issue 341) |

### Textures et matières

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Coût d'une matière** | montrer le coût, par plateforme et par palier | oui | personne | oui | tout | spec 365 (issue 343) |
| **Suivi d'une texture** | suivre une texture dans le journal | aucune | personne | oui | tout | spec 365 (issue 343) |

### Physique, collisions et tissu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Voir les collisions d'un objet** | montrer forme simple, forme exacte ou les deux | simple | personne | oui | tout | spec 365 (issue 344) |
| **Limites dépassées** | montrer les liens qui dépassent leur limite | non | personne | oui | tout | spec 365 (issue 344) |
| **Dessins de débogage de la physique** | choisir formes, contacts, couleurs et épaisseur | éteints | personne | oui | tout | spec 365 (issue 344) |

### Clavier, souris, manettes et écran tactile

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Touches de la console** | choisir la touche qui ouvre la console | celle sous Échap | projet, personne | oui | tout | spec 365 (issue 345) |
| **Console à quatre doigts** | ouvrir la console de cette façon | en essai | projet | oui | tout | spec 365 (issue 345) |
| **Débogage des entrées** | montrer actions, valeurs et appareils à l'écran | éteint | personne | oui | tout | spec 365 (issue 345) |

### Interface du jeu, sous-titres et langues

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Éléments redessinés** | montrer ce qui se redessine, avec une couleur qui s'efface | éteint | personne | oui | tout | spec 365 (issue 346) |
| **Causes du dessin refait** | montrer causes, seuil de durée et liste | éteint | personne | oui | tout | spec 365 (issue 346) |
| **Noms des éléments redessinés** | montrer noms, chemins et nombre de lignes | éteint | personne | oui | tout | spec 365 (issue 346) |
| **Vue en arbre du débogage** | montrer les objets en arbre | oui | personne | oui | tout | spec 365 (issue 346) |

### Audio

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Mesures du son** | montrer force, fréquences et spectre, avec leurs réglages | force | personne | oui | tout | spec 365 (issue 347) |
| **Débogage du son** | montrer sons, distances, voies et coûts | éteint | personne | oui | tout | spec 365 (issue 347) |

### Particules, effets et images plates

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Mesures d'un effet** | montrer nombre, mémoire, ordre, instructions et temps | nombre | personne | oui | tout | spec 365 (issue 349) |
| **Effet enregistré** | garder les images d'un effet, leur nombre et leur place | 5 images | personne | oui | tout | spec 365 (issue 349) |
| **Effets montrés dans le débogage** | choisir sortes, états et textes | tous | personne | oui | tout | spec 365 (issue 349) |
| **Contrôle des particules** | montrer coûts, erreurs et données | éteint | personne | oui | tout | spec 365 (issue 349) |

### Terrain, eau et végétation

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Aides de l'eau** | montrer profondeur, largeur et vitesse, et arrêter les vagues | vitesse | personne | oui | tout | spec 365 (issue 350) |

### Monde ouvert et chargement des scènes

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Débogage des règles** | montrer points, étapes et objets non dessinés | éteint | personne | oui | tout | spec 365 (issue 351) |

### Personnages non joueurs, chemins et foules

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Dessin de la carte** | montrer arêtes, tuiles et distance | arêtes | personne | oui | tout | spec 365 (issue 352) |
| **Décisions suivies** | garder les pas passés et leurs points d'arrêt | 100 pas | personne | oui | tout | spec 365 (issue 352) |
| **Journal des foules** | écrire les places créées, avec un nom court | non | personne | oui | tout | spec 365 (issue 352) |

### Réseau et sécurité

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Mesures du réseau** | compter les messages par sorte et suivre les nouveautés | éteintes | personne | oui | tout | spec 365 (issue 353) |
| **Contrôle du réseau** | montrer objets, tailles, fautes et pertes | éteint | personne | oui | tout | spec 365 (issue 353) |

### Contenus préparés et jeu livré

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Outil de rapport de panne livré** | joindre l'outil au jeu | oui | projet | oui | tout | spec 365, 023 (issue 358) |

### Téléphones, consoles et ordinateurs

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Mesures propres au téléphone** | lire compteurs, chaleur et émulateur | éteintes | personne | oui | tout | spec 365 (issue 359) |
| **Journal d'une machine de construction** | choisir couleurs, taille et lignes montrées | gardées | personne | oui | tout | (issue 359) |
| **Rapport de panne sur ordinateur** | demander l'accord avant l'envoi | demander | personne | oui | tout | spec 365 (issue 359) |

### Débogage et mesure

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Débogage à l'écran** | choisir touche, page, taille et ombre du texte | éteint | projet, personne | oui | tout | spec 365 (issue 364) |
| **Valeurs flottantes** | épingler des valeurs dans la vue et choisir leur place | aucune | personne | oui | tout | spec 365 (issue 364) |
| **Triangles et objets comptés** | choisir taille du texte et budgets par famille | éteints | projet, personne | oui | tout | spec 365 (issue 364) |
| **Retour dans le temps** | enregistrer tout seul, choisir objets, pistes et vitesse | oui en développement | personne | oui | tout ; DEC-364 garde « oui en développement » ; l'issue 364 demandait « non » | spec 365 (issue 364) |
| **Arrêt sur une erreur** | arrêter le programme sur une erreur et sur un message | non | personne | oui | tout | spec 365 (issue 364) |
| **Journal des modules** | éteindre l'affichage de débogage d'un module | montré | personne | oui | tout | (issue 364) |
| **Couleurs des vues de contrôle** | choisir couleurs et bornes de coût, détail et mémoire | livrées | projet | oui | tout | spec 365 (issue 364) |
| **Capture d'une image de la carte** | choisir programme, délai, nombre et contenu | aucun | personne | oui | tout | spec 365 (issue 364) |
| **Ressources de la carte** | montrer les ressources et leurs filtres | toutes | personne | oui | tout | spec 365 (issue 364) |
| **Essais exclus** | exclure un essai, avec sa raison et sa carte graphique | aucun | projet | oui | tout | (issue 364) |
| **Contenus et attentes des essais** | choisir scènes, contenus, délais et cadence attendue | livrés | projet | oui | tout | (issue 364) |
| **Essais automatiques dans l'éditeur** | choisir filtres, tri, groupes et gravité | tous | projet, personne | oui | tout | (issue 364) |
| **Images comparées** | choisir l'image de secours, par plateforme | aucune | projet | oui | tout | (issue 364) |
| **Physique enregistrée** | choisir lecture, dossier, avis et chargement | éteinte | personne | oui | tout | spec 365 (issue 364) |
| **Particules physiques enregistrées** | choisir vitesses, élans, masses et couleurs | vitesses | personne | oui | tout | spec 365 (issue 364) |
| **Contacts enregistrés** | choisir points, taille et texte | points | personne | oui | tout | spec 365 (issue 364) |
| **Liens physiques enregistrés** | choisir axes, forces et texte | axes | personne | oui | tout | spec 365 (issue 364) |
| **Recherches physiques enregistrées** | montrer les recherches et leur texte | montrées | personne | oui | tout | spec 365 (issue 364) |
| **Dessins et caméra enregistrés** | montrer dessins du jeu, caméra et arbres de tri | dessins | personne | oui | tout | spec 365 (issue 364) |
| **Carte de chaleur de la physique** | choisir mesure et taille des cases | coût | personne | oui | tout | spec 365 (issue 364) |
| **Élément choisi sous la souris** | choisir colonnes et mode de choix | tous | personne | oui | tout | spec 365 (issue 364) |
| **Essais automatiques, valeurs avancées** | choisir captures, attente et comparaison | livrées | projet, personne | oui | tout | (issue 364) |
| **Débogage à l'écran, valeurs avancées** | choisir ce qui est dessiné, sa taille et sa durée | éteint | personne | oui | tout | spec 365 ; voir demande 287 (issue 364) |

### Construction du code du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Contrôles pendant l'exécution** | chercher écritures fautives, fuites et courses | éteints | personne | oui | tout | spec 365 (issue 365) |
| **Débogage sur une autre machine** | choisir machine, dossier et accès | aucune | personne | oui | tout | spec 365 (issue 365) |
