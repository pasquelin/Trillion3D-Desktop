# Lumière indirecte — 13. Écarts, demandes, risques, questions ; 14. Découpage en lots (partie 7/7)
Index : [Sommaire et validation](003-lumiere-indirecte-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief et aux règles

| Écart | Coût | Pourquoi |
|-------|------|----------|
| le brief cite « ReSTIR DI/GI et débruitage » pour l'illumination globale | aucun en P3 | DEC-149 l'écarte ; P3 n'a aucun rayon (DEC-138, DEC-364) |
| aucune carte de lumière 2D en P3 | détail du précalcul limité par la brique la plus fine (0,25 m par défaut) ; module plus tard si le critère de Q-LI-1 est atteint | DEC-364 : précalcul par le code des sondes ; question Q-LI-1 |
| retard d'image face à Lumen logiciel (objet mobile hors de l'écran sans rebond ; reflets hors de l'écran seulement près d'une sonde ; détail fin entre sondes par la seule occlusion d'écran) | écart FLIP publié par B-li-1 et le banc de comparaison | aucun traceur en P3 (DEC-364) ; fermé par `P10/022` |
| les objets mobiles ne rebondissent qu'à l'écran | un véhicule rouge hors champ ne teinte pas le mur | aucun traceur en P3 ; `P10/022` ; question Q-LI-2 |

### 13.2 Demandes aux autres designs

Ce design n'écrit dans aucun autre dossier. Chaque demande s'écrit au texte du design visé, par l'agent
qui le conduit ou par le lot nommé ; aucune promesse n'y est retirée (DEC-264).

| Id | Design visé | Demande | Où dans son texte | Lot qui en dépend |
|----|-------------|---------|-------------------|-------------------|
| R-LI-1 | `015` | `SurfaceNeed { before_lighting: true }` : l'image des surfaces existe **avant** `shade` pour les vues où l'occlusion ou les reflets d'écran la demandent ; le chemin `fused` de cette vue passe en `split`, ou écrit l'image dans une passe d'avant ; la table de politique mesure ce choix | §3.10, §3.11, §4 (`SurfaceNeed`) | L5, L7 |
| R-LI-2 | `015` | la forme complète du contrat : `IndirectQuery` et `IndirectSample` (§3.6 ici), `specular_occlusion` appliquée par `015` à son terme split-sum ; un seul axe de recette pour le fournisseur | §3.29 | L1 |
| R-LI-3 | `014` | des **vues de capture en lot** : N sondes × 6 faces de petite taille, en couches d'un tableau quand l'appareil le porte, biais de niveau de détail, sans post-traitement, sans objets mobiles ; et une **vue miroir** avec plan de coupe oblique | vues (`004`), `007` | L3, L8 |
| R-LI-4 | `024` | `ImageZone` gagne la famille « lumière indirecte » : plafond de qualité par terme (u8, ne fait que baisser), échelles du diffus, du spéculaire, de la force et du rayon de l'occlusion ; mêlée comme les autres champs | §3.72, §4.6 (`ImageOverrides`) | L1 |
| R-LI-5 | `032` | §3.10 bis, §3.14 et EX-13 : « reflets d'écran de `lumiere-indirecte` (P10) » devient « (P3, `370-lumiere-indirecte` ; puis `P10/022`) » (DEC-364) | §3.10 bis, §3.14, §2 | L7 |
| R-LI-6 | `015` | `LightSource.indirect_scale` (f32, défaut 1 ; 0 exclut la lumière du rallumage et du précalcul) et `LightSource.bake_shadow` (bool, défaut faux : la lumière reçoit une ombre figée du décor, §3.20 bis) | §3.22 (composant `LightSource`) | L4, L10 |
| R-LI-7 | `024` | `shadow_visibility` répond à une requête **sans pixel**, en un point du monde dans la portée des sondes ; hors de la couverture des ombres, il rend sa valeur de repli et le dit par un drapeau de sortie (compté ici) | §3.10 | L4 |
| R-LI-8 | `369-niveaux-de-rendu` | reprendre la colonne « valeur par niveau » du §9 dans sa table commune | sa table | L1 |
| R-LI-9 | `019-animation` | publier, au pas, la pose des os d'un personnage lisible par la carte (le même tampon que le dessin des peaux), et la liste des os pour générer `BodyOccluders` à l'import | ses sorties | L9 |
| R-LI-10 | `P10-rendu-avance/022-eclairage-global` | garder `AmbientProvider`, `IndirectQuery`, les réserves, le codage, le format des briques ; insérer ses reflets par rayons dans la chaîne du §3.26 ; relire les brevets d'EA (US 10,621,774, US 10,796,474) avant un repli par rayon | son design, à écrire | — |
| R-LI-12 | `024` | une méthode d'ombre **fournie** dans son échelle par lumière et par distance : l'ombre figée du décor de `indirect_baked_shadows` ; la carte vive ne dessine alors que les objets mobiles ; visibilité = minimum des deux | §3.11, §3.10 | L10 |
| R-LI-13 | `024` | `shadow_visibility` multiplie par `body_direct_shadow` (§3.23) quand le module `indirect_body_occlusion` est pris, selon `indirect.body.direct_shadows` ; la propriété de l'ombre par capsules est ici, pas chez `024` | §3.10 | L9 |
| R-LI-11 | `026-particules` | lire l'éclairement du volume par `indirect_volume_irradiance` ; ses lumières restent dans la table de `015` (déjà accordé, R-PTC-3) | son rendu | — |
| — | `tools/crates.tsv`, `docs/regles/16-decoupage-en-crates.md` | la ligne `t3dd_indirect` (P3, couche 3, ce design) et celle de `t3dd_test_scenes_indirect` | lignes neuves | écrites par L1 (DEC-226) |
| — | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | la table des modules connus gagne les dix modules du §3.5 et leurs hôtes par défaut | table des modules | L1, puis chaque lot de module |
| — | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | le domaine `indirect` à l'annuaire | annuaire | L1 |

### 13.3 Risques

| Risque | Ce qui le lèverait | Repli écrit |
|--------|--------------------|-------------|
| la capture coûte trop quand la caméra va vite (tranches neuves de la cascade fine) | B-li-3 ; cache des captures ; captures précalculées des cellules (mode `captured`) | la sonde neuve lit la cascade plus grossière, fondue ; `captures_per_image` réglable |
| fuites malgré la visibilité | B-li-4 | reconstruction locale précalculée (Silvennoinen 2017, §11) pour le précalcul ; volumes posés plus fins dans les intérieurs |
| `shadow_visibility` hors de la couverture des ombres éclaire des surfaces qui devraient être à l'ombre | R-LI-7 ; B-li-1 en intérieur profond | texels hors couverture comptés et dits ; le soleil s'y pondère par la visibilité du ciel de la sonde |
| l'image des surfaces avant la lumière coûte trop en chemin `fused` | B-li-5 | normales reconstruites pour l'occlusion ; rugosité constante pour les reflets, dite |
| brevets : US 8,878,849 (horizon et normale séparés), brevets d'EA sur les reflets, revendications non lues | un conseil en propriété industrielle avant la vente, comme pour `P10/022` (DEC-149, DEC-161) | la forme écrite évite chaque revendication lue (§3.22, §3.25) |
| statut « abandonnée » de US 2021/0012562 lu seulement sur Google Patents | revérifier dans Patent Center (dossier 16/926529) avant L4 | sinon, visibilité par la reconstruction locale (§11) ou un codage de visibilité à nous |
| coût du rallumage sur un appareil modeste | B-li-2 par niveau | mode `baked`, rallumage plus lent, dit |

### 13.4 Questions au mainteneur

Elles ne bloquent pas l'écriture des lots L1 à L9 ; la réponse change seulement L10 et la table des
réglages.

- **Q-LI-1 — Cartes de lumière 2D par maillage.** L'app de référence les offre pour le décor fixe.
  DEC-364 fixe le précalcul par le code des sondes. Options :
  1. **Module plus tard, sur un critère chiffré** (recommandé). P3 n'en écrit pas. B-li-1 mesure la
     scène d'architecture fixe aux niveaux `minimal` et `bas` (mobile, web), occlusion d'écran
     **éteinte** : nos briques (0,25 m au plus fin) contre les cartes de lumière de l'app de
     référence, toutes deux contre la référence tracée. **Seuil qui déclenche le module**
     `indirect_lightmaps` : l'écart FLIP moyen du diffus indirect de nos briques dépasse de plus de
     10 % celui des cartes de lumière, **ou** plus de 5 % des pixels du décor fixe dépassent un FLIP
     de 0,1 alors que les cartes de lumière restent dessous. Le lot neuf s'inscrit alors au plan,
     avec le même code de sondes pour la cuisson (DEC-364). Raison : pas d'UV uniques, pas de
     permutations, aucun recuit pour l'heure tant que la mesure ne montre pas de perte.
  2. Ne jamais les faire.
  3. Les faire dès P3.
  Tranché le 2026-12-19 (DEC-367) : option 1, module plus tard sur le critère chiffré.
- **Q-LI-2 — Rebond des objets mobiles hors de l'écran en P3.** Un objet mobile reçoit la lumière ;
  il ne la renvoie qu'à l'écran. Options :
  1. **Accepter en P3, le donner en P10** (recommandé) : il faut un traceur de scène, travail de
     `P10/022`. Raison : la capture des objets mobiles à chaque image coûterait une capture par sonde
     touchée.
  2. Capturer les grands objets mobiles lents (véhicules arrêtés) comme des objets « rares », sous
     budget, dès P3.
  Tranché le 2026-12-19 (DEC-367) : option 1, rebond hors de l'écran au rendu avancé (P10).

## 14. Découpage en lots

Abréviation : `I/` = `crates/t3dd_indirect/`. Les lots portent le nom court de la spec,
`lumiere-indirecte`, puis un numéro sans trou et un nom en français. Chaque lot vit dans son arbre git,
sur sa branche (DEC-062). **Chaque fichier a un seul propriétaire.** Seule exception : une **ligne de
déclaration** (`mod …;`, l'enregistrement d'une commande, d'un groupe de réglages ou d'un module, une
ligne de `tools/crates.tsv`) dans un fichier d'un autre lot, nommée ci-dessous. Les réglages et
commandes de chaque lot vivent dans ses fichiers (`I/src/settings/<lot>.rs`, `I/src/commands/<lot>.rs`).

| Lot | Contenu | Fichiers possédés | Lignes de déclaration ajoutées ailleurs | Dépend de | Critère de fin |
|-----|---------|-------------------|------------------------------------------|-----------|----------------|
| `lumiere-indirecte-L1-contrat` | crate, module `indirect`, `IndirectProvider` (`AmbientProvider`), `shaders/indirect.slang` avec repli ciel seul et variante neutre, qualité par terme et lecture de la zone, budget et repli ordonné, état, coût, vues de diagnostic de base, mires et crate de mires | `I/Cargo.toml`, `I/src/lib.rs`, `I/src/provider.rs`, `I/src/quality.rs`, `I/src/budget.rs`, `I/src/status.rs`, `I/src/debug.rs`, `I/src/settings/mod.rs`, `I/src/settings/base.rs`, `I/src/commands/mod.rs`, `I/src/commands/base.rs`, `I/shaders/indirect.slang`, `I/tests/contract.rs`, `crates/t3dd_test_scenes_indirect/**` | lignes de `t3dd_indirect` et `t3dd_test_scenes_indirect` dans `tools/crates.tsv` et `members` ; modules à la table de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; domaine à l'annuaire | `015` L3 (`AmbientProvider`) ; `024` (ciel) ; R-LI-2, R-LI-4 | essais `zero_without_provider_is_said`, `sky_only_without_probes`, `effective_quality_is_reported_per_term`, `budget_steps_are_ordered_and_said` verts |
| `lumiere-indirecte-L2-sondes` | module `indirect_probes` : volumes, cascades, réseau, réserve, codages, visibilité, lecture par pixel, bits de lecture, sondes enterrées et dormantes, grille des versions | `I/src/probes/mod.rs`, `I/src/probes/volume.rs`, `I/src/probes/cascades.rs`, `I/src/probes/pool.rs`, `I/src/probes/visibility.rs`, `I/src/settings/probes.rs`, `I/src/commands/probes.rs`, `I/shaders/probes_read.slang`, `I/shaders/probes_encoding.slang`, `I/tests/probes.rs` | `mod probes;` dans `I/src/lib.rs` ; une ligne dans `settings/mod.rs` et `commands/mod.rs` ; l'import de `probes_read.slang` dans `indirect.slang` (une ligne) | L1 | `dead_probe_weighs_zero_never_black`, `far_from_origin_probes_are_stable` verts |
| `lumiere-indirecte-L3-capture` | vues de capture en lot, rééchantillonnage octaédrique, cache des captures, planification sous budget | `I/src/probes/capture.rs`, `I/src/probes/schedule.rs`, `I/shaders/probe_capture.slang`, `I/tests/capture.rs`, `bench/indirect-saccades/**` | `mod capture; mod schedule;` dans `I/src/probes/mod.rs` | L2 ; R-LI-3 | B-li-3 publié ; `capture_scheduler_takes_no_lock` vert |
| `lumiere-indirecte-L4-rallumage` | rallumage, intégration (ZH3, ordre 2, ordre 1), déringage, mélange, convergence, ciel local et cône | `I/src/probes/relight.rs`, `I/shaders/probe_relight.slang`, `I/shaders/probe_integrate.slang`, `I/tests/relight.rs`, `bench/indirect-qualite/**`, `bench/indirect-suivi/**`, `bench/indirect-fuites/**` | `mod relight;` dans `I/src/probes/mod.rs` | L3 ; R-LI-6, R-LI-7 | B-li-1, B-li-4, B-li-10 publiés ; `sky_irradiance_matches_one_estimator`, `emissive_only_scene_bounces`, `still_scene_submits_no_indirect_pass` verts |
| `lumiere-indirecte-L5-occlusion-ecran` | module `indirect_screen_occlusion` : masque de visibilité, rebond proche, historique, gel | `I/src/screen_occlusion.rs`, `I/src/settings/screen_occlusion.rs`, `I/shaders/screen_occlusion.slang`, `I/tests/screen_occlusion.rs`, `bench/indirect-occlusion/**` | `mod screen_occlusion;` dans `I/src/lib.rs` ; une ligne dans `settings/mod.rs` ; l'import dans `indirect.slang` | L1 ; R-LI-1 (sinon normales reconstruites, dit) | `occlusion_never_darkens_direct_or_emission`, `fraction_change_keeps_probe_light` verts ; B-li-8 (part écran) |
| `lumiere-indirecte-L6-sondes-de-reflets` | module `indirect_reflections` : réserve en atlas, capture, rallumage, filtrage, rangement par tuile, parallaxe, normalisation | `I/src/reflections/**`, `I/src/settings/reflections.rs`, `I/src/commands/reflections.rs`, `I/shaders/reflections_*.slang`, `I/tests/reflections.rs`, `bench/indirect-sondes-de-reflets/**` | `mod reflections;` dans `I/src/lib.rs` ; lignes dans `settings/mod.rs`, `commands/mod.rs`, `indirect.slang` ; l'appel des sondes dans `I/shaders/specular_chain.slang` (une ligne) | L3, L4, L7 | B-li-7 publié ; `adding_a_reflection_probe_copies_nothing` vert |
| `lumiere-indirecte-L7-reflets-ecran` | module `indirect_screen_reflections` : pyramide si besoin, tracé, résolution, confiance, historique, chaîne de repli | `I/src/screen_reflections.rs`, `I/src/settings/screen_reflections.rs`, `I/shaders/screen_reflections_*.slang`, `I/shaders/specular_chain.slang`, `I/tests/screen_reflections.rs`, `bench/indirect-reflets/**` | `mod screen_reflections;` dans `I/src/lib.rs` ; lignes dans `settings/mod.rs`, `indirect.slang` | L1 (sans L6, la chaîne passe de l'écran au ciel) ; `032` L3 (`previous_resolved`) ; R-LI-1, R-LI-5 | `reflection_follows_an_exposure_jump`, `screen_history_is_cut_by_every_cut_cause` verts ; B-li-6 (part écran) |
| `lumiere-indirecte-L8-plans` | module `indirect_planar` : reflets projetés, vue miroir sous budget | `I/src/planar.rs`, `I/src/settings/planar.rs`, `I/shaders/planar_project.slang`, `I/tests/planar.rs` | `mod planar;` dans `I/src/lib.rs` ; lignes dans `settings/mod.rs`, `indirect.slang` | L7 ; R-LI-3 | `still_mirror_renders_nothing` vert ; B-li-6 (plans) |
| `lumiere-indirecte-L9-personnages` | module `indirect_body_occlusion` : `BodyOccluders`, génération depuis le squelette, rangement par tuile, occlusion analytique, ombre directe par capsules (`body_direct_shadow`) | `I/src/body.rs`, `I/src/settings/body.rs`, `I/shaders/body_occlusion.slang`, `I/shaders/body_direct_shadow.slang`, `I/tests/body.rs` | `mod body;` dans `I/src/lib.rs` ; lignes dans `settings/mod.rs`, `indirect.slang` | L1 ; R-LI-9, R-LI-13 | `body_and_screen_occlusion_never_double_darken`, `body_direct_shadow_only_beyond_shadow_maps` verts ; B-li-8 publié |
| `lumiere-indirecte-L10-precalcul` | module `indirect_bake` : placement en briques, boucle jusqu'à convergence, empreintes, écriture et chargement (rkyv), modes `captured` et `baked`, commandes `indirect.bake.*`, appel par `cook` ; module `indirect_baked_shadows` (§3.20 bis) | `I/src/bake/**`, `I/src/probes/bricks.rs`, `I/src/baked_shadows.rs`, `I/shaders/baked_shadows.slang`, `I/src/settings/bake.rs`, `I/src/commands/bake.rs`, `I/tests/bake.rs`, `I/tests/baked_shadows.rs`, `bench/indirect-precalcul/**`, `bench/indirect-ombres-figees/**` | `mod bake;` dans `I/src/lib.rs` ; `mod bricks;` dans `I/src/probes/mod.rs` ; lignes dans `settings/mod.rs`, `commands/mod.rs` | L4 ; R-LI-6, R-LI-12 | B-li-9 et B-li-11 publiés ; `baked_shadow_matches_live_shadow` vert ; `bake_rebuilds_only_changed_bricks`, `baked_bricks_load_without_copy`, `bake_crash_leaves_the_editor_alive` verts |
| `lumiere-indirecte-L11-editeur` | section « Lumière indirecte » du panneau « Qualité », lignes d'inspecteur, section « Précalcul », vues de diagnostic, outil de dessin des formes des personnages | `crates/t3dd_editor/src/quality_indirect.rs`, `crates/t3dd_editor/tests/quality_indirect.rs` | l'appel de la section dans `crates/t3dd_editor/src/panels.rs` ; les libellés neufs dans le fichier des libellés de l'éditeur | L1 à L10 | parité du panneau : aucune action sans commande |
| `lumiere-indirecte-L12-comparaison` | scène de comparaison, banc côte à côte, coût global, exemple | `bench/cmp-lumiere-indirecte/**`, `bench/indirect-cout/**`, `bench/indirect-composition/**`, `examples/p3-lumiere-indirecte/**` | la ligne de l'exemple dans `members` du `Cargo.toml` du workspace | L1 à L9 | B-li-2, B-li-5 et le banc de comparaison publiés ; C-10 et C-11 écrits dans le rapport du chantier |

**Ordre.** L1, puis L2, L5, L7 et L9 en parallèle (ils ne touchent pas aux sondes) ; L3 après L2 ; L4
après L3 ; L10 après L4 ; L6 après L4 et L7 ; L8 après L7 ; L11 et L12 à la fin. L6 ajoute une ligne à
`specular_chain.slang` (fichier de L7) : l'appel des sondes de reflets.
