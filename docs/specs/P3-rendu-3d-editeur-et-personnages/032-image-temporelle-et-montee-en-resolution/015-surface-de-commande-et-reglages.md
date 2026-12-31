# Image temporelle — 9. Surface de commande, réglages, constantes (partie 8/10)
Index : [Sommaire et validation](007-image-temporelle-sommaire-et-validation.md)

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md` (PIL-1 à PIL-13). Chaque action et chaque état de ce
système est une commande déclarée une fois, exposée au terminal, en outil MCP et dans le manuel UTCP
(PIL-2). Résultats en JSON, codes d'erreur stables (§4, U4.12). Les commandes s'appliquent au point de
service (PIL-10) : aucun client, aucun coût.

Colonne « Dév. » : commande présente seulement dans les builds de développement et l'éditeur, absente
d'une sortie « production » (DEC-113) ; appelée ailleurs, elle rend `upscale.dev_only`.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Dév. | Événements émis |
|---------------------|-----------|----------|-------|:---:|:---:|-----------------|
| `upscale.status` | `view?` | par vue : méthode voulue et effective, refus et raisons, identité d'historique, fraction (courante, bornes, mode), étendues de rendu et de sortie, gigue (suite, indice, longueur), biais, état de gel, dernière coupure (cause, image), compteurs de coupure par cause, part rejetée de la dernière image relue, `TemporalProfile` (§3.20 ter), mémoire (historiques, fabricant) | lecture | non | non | — |
| `upscale.methods.list` | `device?` | par méthode : disponible ou bloquée et pourquoi, capacité demandée, bornes lues, identité, version de SDK attendue, adresse de la licence, licence acceptée | lecture | non | non | — |
| `upscale.history.cut` | `view?` (toutes si absent), `reason?` (texte libre, rangé au journal) | image où la coupure s'applique | coupure `requested` à l'image suivante | non | non | `upscale.history_cut` |
| `upscale.history.list` | `view?` | par vue et par historique : nom, format, étendue, octets, âge en images ; par fabricant : octets mesurés, source, mode, budget, état | lecture | non | non | — |
| `upscale.vendor.flush` | `method`, `shutdown?` | mesure avant et après, et sa source | détruit les instances du SDK hors de l'image, l'indice de libération posé ; avec `shutdown`, arrête le SDK et rend son cache (§3.45) ; la vue passe à son repli | non (la vue se recrée seule ; aucune donnée de l'utilisateur) | non | `upscale.vendor_flushed`, `upscale.method_changed` |
| `upscale.fraction.force` | `view?`, `fraction?` (absent : enlève le forçage) | fraction posée | suspend la boucle pour la vue | non | oui | `upscale.fraction_changed` (raison `forced`) |
| `upscale.dynamic.status` | `view?` | état de la boucle : modèle `a` et `b`, budget, dernière décision, retard moyen de mesure, images hors budget, garde-fous, `fraction_pinned_low_ms`, blocage et raison | lecture | non | non | — |
| `upscale.dynamic.reset` | `view?` | — | remet le modèle à l'amorce | non | non | — |
| `upscale.jitter.freeze` | `view?`, `index?` | indice figé | fige la gigue à un indice (débogage) | non | oui | — |
| `upscale.jitter.release` | `view?` | — | rend la gigue à sa suite | non | oui | — |
| `upscale.freeze.wake` | `view?` | — | réveille une vue figée (essais, mires) | non | non | `upscale.woken` (cause `requested`) |
| `upscale.debug.view` | `view`, `mode` : `off`, `weight`, `reject`, `disocclusion`, `thin`, `reactive`, `motion`, `translucency`, `decisions`, `jitter` | mode posé | remplace la couleur de vue par la vue de diagnostic, après `Resolve` | non | oui | — |
| `upscale.capture.inputs` | `view`, `path`, `images` | numéro de capture | écrit les entrées du contrat d'une suite d'images (pour un fabricant, une enquête), hors de l'image | non | oui | `upscale.capture_done` |
| `upscale.dataset.capture` | `sequence` (suite de caméras enregistrée), `path`, `images`, `fractions`, `reference_samples` | numéro de capture | capture de données d'entraînement (§3.35), hors de l'image | non | oui | `upscale.dataset_written` |
| `upscale.dataset.list` | `path?` | séquences présentes, octets, fiche de licence | lecture | non | oui | — |
| `upscale.dataset.delete` | `path`, `sequence?`, `dry_run?` | octets rendus | efface des séquences finies (DEC-131) | **oui** (essai à blanc par `dry_run`, PIL-9) | oui | `upscale.dataset_deleted` |
| `upscale.learned.info` | `device?` | poids : empreinte, taille, provenance ; chemin et taille retenus ; calibration | lecture | non | non | — |
| `upscale.learned.load` | `path` | empreinte | charge des poids en fond ; refus dit | non | non | `upscale.weights_loaded` ou `upscale.method_refused` |
| `upscale.learned.calibrate` | `device?` | `Calibration` | relance la calibration hors de l'image | non | non | `upscale.calibrated` |

**Exemple de réponse de `upscale.status`** (forme, valeurs d'exemple ; les noms des champs sont ceux
du schéma, PIL-6) :

```json
{
  "views": [{
    "view": "main",
    "method": { "wanted": "auto", "effective": "accumulate",
                "refused": [{ "method": "learned", "refusal": "module_not_chosen" }] },
    "history": { "identity": "accumulator/1", "format": "r11g11b10", "age_images": 412,
                 "bytes": 49766400 },
    "fraction": { "mode": "dynamic", "current": "8/16", "min": "8/16", "max": "16/16",
                  "render_extent": [1920, 1080], "output_extent": [3840, 2160] },
    "jitter": { "sequence": "halton23", "index": 17, "length": 33 },
    "mip_bias": -2.0,
    "freeze": { "frozen": false, "images_since_wake": 17, "after_images": 66 },
    "last_cut": { "cause": "camera_jump", "image": 10231 },
    "cuts_by_cause": { "first_image": 1, "requested": 3, "camera_jump": 2, "mass_rejection": 0,
                       "format_changed": 0, "method_changed": 0, "resource_lost": 0 },
    "reject_share_last": 0.021,
    "profile": { "history_images": 32, "follow_images": 0, "forget_images": 6,
                 "freeze_after_images": 66 },
    "vendor_memory": null
  }]
}
```

**Une session au terminal** (le binaire de commande du moteur, `t3dd`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) :

```text
t3dd upscale.methods.list
t3dd settings.set upscale.method metalfx --scope project
t3dd settings.set upscale.vendor.memory_budget_mib 256 --scope platform
t3dd upscale.status --view main
t3dd upscale.history.cut --view main --reason "cinématique, plan 4"
t3dd upscale.fraction.force --view main --fraction 0.625        # build de développement
t3dd upscale.debug.view --view main --mode reject
t3dd upscale.vendor.flush --method metalfx
```

**L'origine d'une valeur** (REG-5, REG-14). L'ordre des sources est celui du registre (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) :
défaut du moteur, niveau de rendu, projet, plateforme, scène, utilisateur, session. `settings.get`
rend la valeur effective et sa source. Écrire `upscale.fraction` quand `upscale.fraction.mode` vaut
`dynamic` rend une réponse qui le dit : la valeur est gardée, elle ne prend effet qu'en mode `fixed`
(REG-14, « jamais sans effet en silence »). Écrire `upscale.method = dlss` sur un Mac rend la méthode
effective et la raison du refus.

**Les valeurs par niveau, en un coup d'œil** (cinq niveaux, DEC-348 ; toutes à mesurer ; les noms des niveaux sont ceux que
choisira `niveaux-de-rendu`) :

| Réglage | 0 (mini) | 1 (bas) | 2 (moyen) | 3 (haut) | 4 (sans plafond) |
|---------|----------|---------|-----------|----------|------------------|
| `upscale.fraction.min` | 0,375 | 0,375 | 0,375 | 0,375 | 0,375 |
| `upscale.fraction.max` | 1 | 1 | 1 | 1 | 2 |
| `upscale.fraction.render_megapixels` | 0,5 | 1,0 | 2,07 | 3,7 | 8,3 |
| `upscale.history.format` | R11G11B10 | R11G11B10 | R11G11B10 | R11G11B10 | RGBA16F |
| `upscale.history.weight_cap` | 8 | 12 | 16 | 16 | 24 |
| `upscale.history.read` | bilinéaire | bilinéaire | bicubique | bicubique | bicubique |
| `upscale.translucency.mode` (décision DEC-360) | `merged` | `merged` | `separate` | `separate` | `separate` |
| `upscale.thin.enabled` | non | non | oui | oui | oui |
| `upscale.vendor.memory_budget_mib` | 0 | 0 | 0 | 0 | 0 |

**Ce que chaque commande touche, et l'essai qui la garde.**

| Commande | Lit | Écrit | Essai |
|----------|-----|-------|-------|
| `upscale.status` | copie publiée par vue | — | `status_reads_without_touching_the_image` (aucune attente, aucune allocation dans l'image) |
| `upscale.methods.list` | registre, capacités lues | — | `methods_list_says_each_block_reason` |
| `upscale.history.cut` | — | demande de coupure de la vue | `requested_cut_applies_next_image_and_is_said` |
| `upscale.history.list` | graphe, mesures des fabricants | — | `vendor_memory_is_shown_with_its_source` |
| `upscale.vendor.flush` | — | objet du SDK | `vendor_flush_gives_the_memory_back` |
| `upscale.fraction.force` | bornes | fraction de la vue | `fraction_never_leaves_the_published_bounds` |
| `upscale.dynamic.status`, `.reset` | état de la boucle | état de la boucle | `controller_reset_returns_to_the_warm_up` |
| `upscale.jitter.freeze`, `.release` | — | indice de la vue | `frozen_jitter_index_is_held_and_released` |
| `upscale.freeze.wake` | — | fait de réveil | `frozen_view_wakes_on_each_fact` |
| `upscale.debug.view` | — | variante de diagnostic de `Resolve` | `debug_view_is_absent_from_production` |
| `upscale.capture.inputs` | entrées de la vue | fichiers, hors image | `capture_runs_off_the_image` |
| `upscale.dataset.*` | suite de caméras | fichiers, hors image | `dataset_capture_runs_off_the_image` ; `dataset_delete_dry_run_deletes_nothing` |
| `upscale.learned.*` | fichier de poids, appareil | poids chargés, calibration | `bad_weights_fall_back_to_accumulate` ; `calibration_never_runs_in_a_game_image` |

**Les vues de diagnostic** (`upscale.debug.view`, builds de développement et éditeur). Chaque mode est
une variante de la passe `upscale_accumulate` (axe `debug`, absent d'une sortie « production ») ; elle
écrit une image de diagnostic dans la couleur de vue, après le mélange, sans changer l'historique.

| Mode | Ce qui est montré | À quoi il sert |
|------|-------------------|----------------|
| `weight` | poids accumulé `W / w_cap`, du noir (vide) au blanc (plein) | voir où l'image est neuve |
| `reject` | part rejetée `r` par pixel | régler la boîte, trouver un fantôme |
| `disocclusion` | pixels découverts et hors de l'écran, deux couleurs | vérifier la profondeur et le mouvement |
| `thin` | masque des objets fins | régler `thin.max_pixels` |
| `reactive` | réactivité finale (matière, transparence, animation, mouvement inconnu) | vérifier les masques des autres designs |
| `motion` | mouvement dilaté, teinte = direction, clarté = longueur | les quatre erreurs d'enregistrement (§3.13) |
| `translucency` | transmittance de la couche transparente | vérifier `024` |
| `decisions` | noyau, `ρ`, `κ` de l'étage 2 | lire ce que le réseau décide |
| `jitter` | position de l'échantillon dans le pixel de sortie | voir la couverture de la suite |

**Ce qu'un jeu emploie** (PIL-13 : une IA joue aussi). Un jeu appelle `upscale.history.cut` à une
téléportation, à un changement de plan d'une cinématique, à un retour au menu. Son menu d'options
écrit, en portée utilisateur, `upscale.method`, `upscale.fraction.mode`, `upscale.fraction`,
`upscale.dynamic.budget_ms` et le niveau de rendu. Une IA qui teste le jeu lit `upscale.status` pour
constater l'effet de ce qu'elle a changé (PIL-4), et s'abonne à `upscale.history_cut` pour vérifier
qu'une téléportation a bien coupé.

**Abonnements.** Un événement sans abonné ne coûte qu'une écriture dans la file bornée du module
(PIL-10) ; aucun client, aucun coût de plus. Les événements d'une image partent au point de service
suivant, groupés.

**Les bancs et les mires** se lancent par les commandes de leur outil (`bench/` et `mires`) ; elles
appellent les commandes ci-dessus et rendent leurs résultats en JSON avec les réglages en vigueur
(REG-10). Aucune commande de banc n'est propre à ce design.

**Export web.** Les commandes `upscale.*` n'existent pas dans le jeu exporté vers le navigateur ; la
table de correspondance vers les actions de Trillion3D appartient à l'export (`docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md`, T3D-7).
Ce que devient chaque fonction : §8, « Export web ».

**Les réglages sont aussi des commandes** : `settings.get`, `settings.set`, `settings.list` du registre
(`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) lisent et écrivent chaque ligne de la table ci-dessous. Choisir l'agrandisseur, la
fraction, la boucle et la qualité se fait par eux (brief de P3, « Surface de commande minimale » :
choisir l'upscaler, le rapport de résolution, réinitialiser l'historique).

**Événements** (PIL-12) :

| Événement | Charge | Quand |
|-----------|--------|-------|
| `upscale.history_cut` | `view`, `cause`, `image` | chaque coupure ; la coupure par la carte est émise à sa relecture, avec l'image où elle a eu lieu |
| `upscale.method_changed` | `view`, `from`, `to`, `reason` | changement de méthode effective |
| `upscale.method_refused` | `view`, `method`, `refusal` | une méthode voulue ou de repli refusée |
| `upscale.fraction_changed` | `view`, `from`, `to`, `reason` | chaque changement de fraction |
| `upscale.frozen` | `view`, `image` | gel |
| `upscale.woken` | `view`, `cause` (le fait qui a changé) | réveil |
| `upscale.vendor_flushed` | `method`, `bytes_before`, `bytes_after`, `source` | libération |
| `upscale.weights_loaded`, `upscale.calibrated` | empreinte ; chemin et taille | fin de chargement, de calibration |
| `upscale.capture_done`, `upscale.dataset_written`, `upscale.dataset_deleted` | numéro, chemin, octets | fin |

**Ce qui n'est pas exposé.** Rien. Toute action du panneau de l'éditeur (ci-dessous) appelle une de ces
commandes (PIL-3). Le choix d'un agrandisseur de fabricant est un réglage.

**Parité** (PIL-11). L'essai de parité du registre couvre ces commandes et ces réglages ; un lot qui
ajoute une commande l'y voit échouer s'il manque une surface.

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Portées : moteur (défaut), niveau, projet, plateforme,
scène, utilisateur, session. Colonne « Niveaux » : cinq valeurs, niveaux 0 (mini) · 1 · 2 · 3 · 4 (sans plafond), DEC-348 ; « — » : une
seule valeur. Provenance des défauts : **mesure** (le banc qui le fixera), **règle** lue sur le
matériel, **source** citée, **Trillion3D** (point de départ, T3D-9), **à mesurer**.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Niveaux |
|---------|------|--------------------------|--------|-------|--------|:---:|---------|
| `upscale.method` | choix : `auto`, `accumulate`, `learned`, `simple`, `edge_antialias`, `metalfx`, `metalfx_spatial`, `dlss`, `fsr`, `xess`, `off` (règle de `off` : §3.6) | `auto` (§3.6) | — | — | projet, plateforme, scène, utilisateur | rechargement de la contribution (hors image) | — |
| `upscale.fallback` | liste de méthodes | `[accumulate, simple]` | 0 à 7 (avec la méthode voulue, au plus 8 refus lisibles, `EffectiveMethod`) | — | projet, plateforme | immédiat | — |
| `upscale.fraction.mode` | choix : `fixed`, `pixel_budget`, `dynamic` | `dynamic` (DEC-336) ; la sortie de film pose `fixed` ; sans mesure de temps ou sans R-U1, la vue tombe sur `pixel_budget`, dit (§3.37) | — | — | projet, plateforme, utilisateur | immédiat | — |
| `upscale.fraction` | flottant | 0,5 ; à mesurer | `[fraction.min, fraction.max]` | fraction par axe | projet, scène, utilisateur | rechargement (sans R-U1) ; immédiat (avec) | — |
| `upscale.fraction.min` | flottant | 0,375 (6/16) à tous les niveaux : le mode `ModeTurbo` (6/16) et le champ « Échelle » à 33 % de l'éditeur doivent pouvoir s'écrire (§3.2 bis, REG-6) ; à mesurer | 0,25 à 1 | fraction | niveau, projet, plateforme | immédiat | par niveau |
| `upscale.fraction.max` | flottant | 1 · 1 · 1 · 1 · 2 | 0,25 à 2 | fraction | niveau, projet, plateforme | rechargement (capacité) | par niveau |
| `upscale.fraction.step_denominator` | entier | 16 ; Trillion3D (« par seizièmes ») ; à mesurer B11 | 4 à 64 | — | moteur, projet | rechargement | — |
| `upscale.fraction.render_megapixels` | flottant | 0,5 · 1,0 · 2,07 · 3,7 · 8,3 ; Trillion3D (0,5 à 4K, 0,73 en 1080p) ; à mesurer | 0,25 à 33 | Mpx | niveau, plateforme, utilisateur | immédiat | par niveau |
| `upscale.dynamic.budget_ms` | flottant ou `auto` | `auto` = période de l'écran lue (règle) | 1 à 100 | ms | projet, plateforme, utilisateur | immédiat | — |
| `upscale.dynamic.headroom` | flottant | 0,10 ; Trillion3D (« marge 10 % ») ; à mesurer B11 | 0 à 0,5 | fraction | projet, plateforme | immédiat | — |
| `upscale.dynamic.forgetting` | flottant | 0,95 ; à mesurer B11 | 0,5 à 0,999 | — | moteur | immédiat | — |
| `upscale.dynamic.up_margin` | flottant | 0,05 ; à mesurer B11 | 0 à 0,5 | fraction | moteur, projet | immédiat | — |
| `upscale.dynamic.up_hold_ms` | entier | 500 ; à mesurer B11 (Trillion3D : 4 s) | 0 à 10 000 | ms | moteur, projet | immédiat | — |
| `upscale.dynamic.panic_images` | entier | 2 ; T-RND-49 (« deux images de suite ») | 1 à 8 | images | moteur | immédiat | — |
| `upscale.dynamic.panic_steps` | entier | 2 ; à mesurer B11 | 1 à 16 | pas | moteur | immédiat | — |
| `upscale.dynamic.coarse_timing_headroom` | flottant | 0,05 ; à mesurer B11 | 0 à 0,3 | fraction | moteur | immédiat | — |
| `upscale.dynamic.window_images` | entier | 32 ; à mesurer | 4 à 256 | images | moteur | rechargement | — |
| `upscale.dynamic.prior_variance` | flottant | 10⁴ ; à mesurer | 1 à 10⁸ | — | moteur | immédiat | — |
| `upscale.dynamic.warmup_images` | entier | 8 ; à mesurer | 0 à 120 | images | moteur | immédiat | — |
| `upscale.dynamic.max_changes_per_second` | entier | 30 ; à mesurer B11 (EX-9) | 1 à 120 | changements par seconde | moteur, projet | immédiat | — |
| `upscale.dynamic.policy` | nom d'une politique enregistrée | `measured` (EX-10) | — | — | projet | immédiat (au point de service) | — |
| `upscale.view.fraction_weight` | flottant | 1 | 0,25 à 4 | — | scène, session (par vue) | immédiat | — |
| `upscale.view.jitter_source` | nom de vue ou vide | vide | — | — | scène (par vue) | immédiat | — |
| `upscale.jitter.sequence` | choix : `halton23`, `r2` | `halton23` ; source (Karis 2014, Apple WWDC 2022) ; B1 décide | — | — | moteur, projet | immédiat | — |
| `upscale.jitter.samples_per_pixel` | entier | 8 ; source (Apple S9) | 1 à 32 | échantillons | moteur, projet | immédiat | — |
| `upscale.mip_bias.offset` | flottant | −1 ; source (Apple S9) ; à mesurer B1 | −2 à 1 | niveaux de détail | projet, plateforme | immédiat | — |
| `upscale.mip_bias.min` | flottant | −3 | −6 à 0 | niveaux | moteur | immédiat | — |
| `upscale.history.format` | choix : `r11g11b10`, `rgba16f` | R11G11B10 · R11G11B10 · R11G11B10 · R11G11B10 · RGBA16F | — | — | niveau, projet | rechargement (coupure annoncée) | par niveau |
| `upscale.history.weight_cap` | entier | 8 · 12 · 16 · 16 · 24 ; à mesurer B1, B4 | 2 à 64 | échantillons | niveau, projet | immédiat | par niveau |
| `upscale.history.read` | choix : `bilinear`, `bicubic` | bilinéaire · bilinéaire · bicubique · bicubique · bicubique | — | — | niveau | rechargement | par niveau |
| `upscale.history.dither` | booléen | vrai ; Trillion3D (D-35) | — | — | moteur | immédiat | — |
| `upscale.kernel.sigma` | flottant | 0,5 ; à mesurer B1 | 0,2 à 2 | pixels de sortie | moteur, projet | immédiat | — |
| `upscale.kernel.sigma_fill` | flottant | 1,0 ; à mesurer B1, B4 | 0,5 à 4 | pixels de sortie | moteur, projet | immédiat | — |
| `upscale.reject.strength` | flottant | 1,0 ; à mesurer B4 | 0 à 2 | — | moteur, projet | immédiat | — |
| `upscale.depth.tolerance` | flottant | 1,0 ; à mesurer B4 | 0,1 à 16 | empreintes de pixel | moteur | immédiat | — |
| `upscale.translucency.mode` | choix : `separate`, `merged` | `merged` · `merged` · `separate` · `separate` · `separate` ; décision DEC-360 (précise DEC-324 Q-2) ; B4 publie les coûts | — | — | niveau, projet | rechargement | par niveau |
| `upscale.translucency.reactive_cap` | flottant | 0,9 ; source (AMD, FSR 2, « around 0.9 ») | 0 à 1 | — | moteur, projet | immédiat | — |
| `upscale.translucency.motion_cutoff` | flottant | 0,5 ; à mesurer (`ghost-resolve`, R-OCI-12) | 0 à 1 | transmittance | moteur, projet | immédiat | — |
| `upscale.thin.enabled` | booléen | non · non · oui · oui · oui ; DEC-324 Q-1 | — | — | niveau | rechargement | par niveau |
| `upscale.thin.max_pixels` | entier | 2 ; à mesurer (`fine-detail-flicker`) | 1 à 4 | pixels sur 9 | moteur | immédiat | — |
| `upscale.thin.box_expand` | flottant | 1,5 ; à mesurer | 1 à 4 | — | moteur | immédiat | — |
| `upscale.pixel_animation.reactive` | flottant | 0,5 ; à mesurer (`ghost-resolve`) | 0 à 1 | — | moteur, projet | immédiat | — |
| `upscale.motion_unknown.reactive` | flottant | 0,8 ; à mesurer (`ghost-resolve`) | 0 à 1 | — | moteur, projet | immédiat | — |
| `upscale.cut.angle_fov_ratio` | flottant | 1,0 ; règle (un champ de vision entier : rien ne se recouvre) | 0,1 à 4 | — | moteur, projet | immédiat | — |
| `upscale.cut.jump_m` | flottant | 100 ; à mesurer (`motion-reprojection`) | 0,1 à 10⁶ | m | projet, scène | immédiat | — |
| `upscale.cut.reject_share` | flottant | 0,5 ; à mesurer (`motion-reprojection`) | 0,05 à 1 | part | moteur, projet | immédiat | — |
| `upscale.cut.count_threshold` | flottant | 0,5 ; à mesurer | 0 à 1 | — | moteur | immédiat | — |
| `upscale.freeze.enabled` | booléen | vrai ; T-RND-50 | — | — | projet, utilisateur | immédiat | — |
| `upscale.freeze.after_images` | entier ou `auto` | `auto` = 2 × L(f) ; à mesurer B5 | 1 à 4096 | images | moteur, projet | immédiat | — |
| `upscale.simple.filter` | choix : `bicubic`, `edge_adaptive` | `bicubic` ; B1 décide | — | — | projet, plateforme | rechargement | — |
| `upscale.edge_antialias.algorithm` | choix : `auto`, `cmaa2`, `smaa` | `auto` : la table de politique ; sans mesure, `cmaa2` (§3.28 ter) ; B1 décide | — | — | projet, plateforme | rechargement | — |
| `upscale.edge_antialias.threshold` | flottant | 0,05 ; à mesurer (B1 : bords trouvés contre faux bords sur la mire `fine-detail-flicker`) ; écart de luminance qui fait un bord | 0,01 à 0,5 | luminance relative | projet | immédiat | 0,1, 0,08, 0,05, 0,05, 0,03 |
| `upscale.edge_antialias.capture_views` | booléen | vrai : les vues `Capture` et les reflets plans à pleine définition prennent `edge_antialias` au lieu de `off` | — | — | projet | rechargement | — |
| `upscale.learned.size` | choix : `auto`, `s`, `m`, `l` | `auto` (calibration, §3.36 ter) | — | — | projet, plateforme, utilisateur | rechargement | — |
| `upscale.learned.path` | choix : `auto`, `matrix`, `int8_dot`, `plain` | `auto` (calibration) | — | — | moteur, plateforme | rechargement | — |
| `upscale.learned.budget_ms` | flottant ou `auto` | `auto` = 10 % de la période de l'écran ; à mesurer | 0,1 à 10 | ms | projet, plateforme | immédiat | — |
| `upscale.learned.keep_clip` | booléen | vrai ; B4, B13 décident | — | — | moteur | rechargement | — |
| `upscale.learned.reads_weight` | booléen | **faux** (la variante sans lecture, hors de tout doute de brevet) ; les deux variantes sont écrites et mesurées par B13 (DEC-336) ; vrai seulement si B13 la montre meilleure et que le conseil l'admet | — | — | moteur | rechargement | — |
| `upscale.learned.first_layer_half` | booléen | faux ; B2 décide | — | — | moteur | rechargement | — |
| `upscale.learned.kernel_min_px`, `upscale.learned.kernel_max_px` | flottants | 0,2 et 3,0 ; à mesurer | 0,05 à 8 | pixels de sortie | moteur | rechargement | — |
| `upscale.learned.calibrate_runs` | entier | 16 | 1 à 256 | lancements | moteur | immédiat | — |
| `upscale.vendor.quality` | choix par méthode : `quality`, `balanced`, `performance`, `ultra_performance` | `quality` | — | — | projet, plateforme, utilisateur | rechargement | — |
| `upscale.vendor.memory_budget_mib` | entier | 0 (aucun budget) ; DEC-331 | 0 à 65 536 | Mio | plateforme, niveau, utilisateur | immédiat | par niveau |
| `upscale.vendor.licence_accepted` | booléen par méthode | faux | — | — | projet | build | — |
| `upscale.dataset.path` | chemin | vide (refus tant qu'il n'est pas posé) | — | — | utilisateur | immédiat | — |
| `upscale.dataset.images` | entier | 120 ; à mesurer B12 | 8 à 10 000 | images | session | immédiat | — |
| `upscale.dataset.reference_samples` | entier | 64 ; à mesurer (FLIP entre N et 2N) | 4 à 4096 | échantillons | session | immédiat | — |

**Les réglages « au rechargement » : ce qu'ils coûtent, et pourquoi ils ne sont pas immédiats**
(REG-7 : chacun dit sa raison).

| Réglage | Ce qui se refait | Coût | Coupe l'historique ? |
|---------|------------------|------|:---:|
| `upscale.method` | la contribution de la sortie, compilée en fond ; l'objet d'un SDK créé hors image | une compilation de graphe, hors de l'image ; la vue garde l'ancienne méthode jusqu'à l'échange | seulement si l'identité change |
| `upscale.fraction` (sans R-U1) | la capacité des ressources d'avant `Resolve` | idem | non |
| `upscale.fraction.max` | la capacité | idem | non |
| `upscale.fraction.step_denominator` | les suites de gigue de la vue | une allocation hors de l'image | non |
| `upscale.history.format` | les historiques (format neuf) | idem | **oui**, annoncé (`format_changed`) |
| `upscale.history.read`, `upscale.translucency.mode`, `upscale.thin.enabled`, `upscale.simple.filter`, `upscale.edge_antialias.algorithm` | les pipelines de la passe (autre valeur d'axe) | pipelines déjà préparés au chargement (C-3) ; la contribution change de variante | non |
| `upscale.learned.size`, `.path`, `.keep_clip`, `.reads_weight`, `.first_layer_half` | les pipelines de l'étage 2, ses activations | idem | non |
| `upscale.vendor.quality` | l'objet du SDK | une recréation hors de l'image | oui (`method_changed`, même méthode, objet neuf) |
| `upscale.dynamic.window_images` | la file des mesures | une allocation hors de l'image | non |
| `upscale.vendor.licence_accepted` | le build | au build suivant | — |

Aucun de ces réglages ne compile un shader dans une image : les variantes sont dans l'inventaire du
projet, préparées par la porte de chargement de `013` pour les niveaux et les méthodes que le projet
déclare.

**Règles d'accord entre réglages** (REG-6), vérifiées à l'écriture, le refus dit la règle :

- `fraction.min ≤ fraction ≤ fraction.max` ; `fraction.max > 1` seulement si la méthode effective
  l'admet ;
- `method = learned` sans le module `upscale_learned` : refus `module_not_chosen` (la valeur est
  gardée, la méthode effective est dite) ;
- `history.format = rgba16f` demande `translucency.mode` quelconque, mais coupe l'historique : la
  réponse le dit ;
- `vendor.memory_budget_mib` posé sur une méthode sans mesure possible : la réponse dit la source
  qui sera employée.

### Constantes gardées en dur

| Constante | Valeur | Raison |
|-----------|--------|--------|
| taille d'un groupe de calcul des deux passes | 8 × 8 | invariant de structure : la tuile partagée et son bord sont dimensionnés dessus ; une autre taille est une autre variante de shader, non un réglage (une variante par appareil pourrait l'être plus tard, si B2 le montre) |
| bord de la tuile partagée | 1 pixel de rendu | invariant : le voisinage est 3 × 3 |
| voisinage du rejet | 3 × 3 | invariant de l'algorithme ; l'élargir est un autre algorithme, mesuré à part |
| bits du masque (§3.5) | 0 à 3, 4, 5 | contrat de format avec `014` |
| largeur du poids accumulé | 8 bits | format de l'historique, versionné par `HistoryIdentity` |
| bases de Halton | 2 et 3 | définition de la suite |
| `L(f)` impair | — | raison mathématique (§3.11) |
| signature et version du fichier de poids | — | identifiant de format |

**Couverture.** Le rapport de chaque lot publie la ligne « Couverture de commande » (règle n°3) : actions
livrées, actions exposées, écart (cible 100 %) ; et la ligne « Couverture des réglages » (C-9) : valeurs
de comportement du lot, réglages déclarés, écart (cible 100 %). Un nombre littéral nu dans le code
d'un lot est un défaut, sauf les constantes de la table ci-dessus.

### Dans l'éditeur

La table et la règle sont dans la tête du design (§9 de `007-image-temporelle-sommaire-et-validation.md`).
Le panneau « Qualité » n'appelle que les commandes et les réglages de cette partie (PIL-3).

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
| **Finesse de la vue** | forcer la part de points calculés dans une seule vue | auto | personne | oui | tout | spec 032 (issue 331) |

### Éditeur, filtres d'affichage de la vue

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Adoucissement des bords** | allumer ou éteindre l'adoucissement | allumé | personne | oui | tout | spec 032 (issue 332) |
| **Finesse calculée** | appliquer ou non la part de points calculés | oui | personne | oui | tout | spec 032 (issue 332) |

### Éditeur, préférences

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Finesse des vues sur écran dense** | calculer tous les points d'un écran dense | non | personne | oui | vue calculée à la finesse de l'écran, sans choix | spec 032 (issue 333) |
| **Finesse des vues par usage** | choisir la règle de finesse pour vue animée, immobile, téléphone, casque et rayons | auto | personne, projet | oui | tout | spec 032 (issue 333) |
| **Bornes de finesse des vues** | choisir la taille minimale et maximale calculée | 720 à 2160 lignes | personne, projet | oui | tout | spec 032 (issue 333) |

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Finesse qui suit la cadence** | baisser la finesse pour tenir un temps par image | oui | personne, projet | oui | tout | spec 032 (issue 338) |
| **Finesse automatique selon l'écran** | choisir la finesse calculée pour trois tailles d'écran | auto | projet | oui | tout | spec 032 (issue 338) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Adoucissement des bords au départ** | choisir la méthode, par genre d'appareil | dans le temps | projet, plateforme | oui | tout | spec 032 (issue 341) |
| **Montée en finesse** | calculer petit et agrandir | oui | projet, plateforme | oui | tout | spec 032 (issue 341) |
| **Finesse du calcul au départ** | choisir le pourcentage pour bureau, téléphone, casque et rayons | auto | projet, plateforme | oui | tout | spec 032 (issue 341) |
| **Montée en finesse, valeurs avancées** | choisir historique, netteté, traînées et précision | selon le palier | projet, plateforme | oui | tout | spec 032 (issue 341) |
| **Adoucissement des bords, valeurs avancées** `upscale.edge_antialias.threshold` | choisir échantillons et filtre | selon le palier | projet, plateforme | oui | tout | spec 032 (issue 341) |
| **Finesse automatique, valeurs avancées** | choisir bornes, durée visée et vitesse de changement | 50 à 100 % | personne, projet, plateforme | oui | tout | spec 032 (issue 341) |
| **Nettoyage du bruit par réseau appris** | choisir l'outil, la carte et la qualité | auto | projet, personne, plateforme | oui | tout | spec 032 (issue 341) |

### Paliers de qualité et appareils

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Finesses proposées** | choisir les noms et pourcentages de finesse | cinq | projet | oui | tout | spec 032 (issue 342) |
| **Méthode d'adoucissement par palier** | choisir finesse gardée, rejet et réemploi des images | par palier | projet, personne | oui | tout | spec 032 (issue 342) |
| **Agrandissement final par palier** | choisir le filtre et la mémoire d'images | par palier | projet, personne | oui | tout | spec 032 (issue 342) |
