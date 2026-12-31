# Tracé de chemins — 4. API ; 5. Exécution ; 6. Mémoire ; 9. Commandes, événements, réglages
Index : [003-trace-de-chemins-sommaire-et-validation.md](003-trace-de-chemins-sommaire-et-validation.md)

## 4. API publique

Esquisses de signatures. Aucune générique publique entre crates (D14). Les types sont des données ; aucun
`Rc` ni `Arc` (D1).

```rust
// t3dd_path_tracer — module `path_tracer`
pub enum TraceMode { Reference, Film, Preview }
pub enum GeometryDetail { SameAsView, FullDetail }
pub enum PathClass { Direct, IndirectDiffuse, IndirectSpecular, Transmission, Emission, Volume, Subsurface }

pub struct TraceRequest {
    pub view: ViewOutputId,          // vue de 014
    pub mode: TraceMode,
    pub geometry: GeometryDetail,
    pub planes: TracePlanes,         // classes, groupes de lumières, données du débruiteur (bits)
    pub job_seed: u64,               // graine du travail (367)
}

pub struct TraceProgress {
    pub samples_done: u32,
    pub noise_flip: f32,             // HDR-FLIP des deux demi-images
    pub converged: bool,
    pub bias_flags: BiasFlags,       // plafond, repondération, sécurité de rebonds atteinte
    pub texture_misses: u32,         // pages de texture absentes, niveau résident pris
}

pub trait PathTracer {               // façade du module, objet unique du monde
    fn start(&mut self, request: &TraceRequest) -> Result<TraceId, TraceError>;
    fn stop(&mut self, id: TraceId) -> Result<(), TraceError>;
    fn progress(&self, id: TraceId) -> Result<TraceProgress, TraceError>;
    fn add_samples(&mut self, id: TraceId, keys: SampleKeyRange) -> Result<(), TraceError>; // pour 367
}

// Toujours dans t3dd_path_tracer : les deux étapes hors temps réel (006 §3.16, §3.17).
// Le cadre de débruitage, sa crate et ses réglages sont ceux de 022 (`t3dd_denoise`).
pub enum UnetBackend { Shader, OidnLibrary }
pub struct OfflineDenoiseInputs { pub color: TextureId, pub albedo: TextureId, pub normal: TextureId,
                                  pub half_a: TextureId, pub half_b: TextureId }
pub fn record_unet(graph: &mut GraphBuilder, backend: UnetBackend,
                   inputs: &OfflineDenoiseInputs, out: TextureId) -> Result<(), TraceError>;
pub fn record_film_filter(graph: &mut GraphBuilder, range: FilmFrameRange,
                          frames: &[StoredFrameId], out: &[TextureId]) -> Result<(), TraceError>;
```

| Code d'erreur | Quand |
|---------------|-------|
| `pathtrace.module_off` | le module n'est pas choisi ou est éteint |
| `pathtrace.no_ray_scene` | `022` n'a pas de scène tracée pour ce monde |
| `pathtrace.path_blocked` | aucun chemin de traversée sur ce matériel (processeur seul) |
| `pathtrace.reference_too_noisy` | une comparaison demandée avant que la règle du bruit soit tenue |
| `pathtrace.plane_unknown` | un groupe de lumières ou une classe inconnue |
| `pathtrace.unet_weights_missing` | poids du réseau absents du jeu livré |
| `pathtrace.oidn_unavailable` | la crate-frontière n'est pas dans ce jeu ou sur cette plateforme |
| `pathtrace.film_filter_stale` | une image voisine nommée dans la fiche a changé : la plage est à refaire |

## 5. Modèle d'exécution

| Travail | Où | Quand | Attente |
|---------|----|-------|---------|
| préparation du graphe des passes du traceur | tâche de préparation du rendu (`012`) | une fois, puis à un changement de forme | aucune |
| lots du front d'onde | carte, file de calcul ; asynchrone si la carte a une file de calcul à part | à chaque image tant que non convergé | aucune |
| arbre de lumières, carte du ciel, grilles de volumes | carte | à leur changement | aucune |
| lecture de l'avancement | anneau de lecture de `010`, sans attente | une image plus tard | aucune |
| réseau en U aux paliers | carte, file de calcul asynchrone | à chaque palier, vue immobile | aucune ; l'affichage prend la copie prête |
| aperçu qui bouge | cadre de `022`, mode `path_traced` | à chaque image | celles de `022` |
| réseau en U du film | carte | fin d'image de film, étape `images` | le film attend la carte (`367`, `lockstep`) |
| filtre du film | carte | étape `denoise`, par plage | hors temps réel, l'attente est permise |
| bibliothèque d'Intel | tâche de service ou carte selon la bibliothèque | fin d'image de film | jamais dans une image de l'éditeur |

Simulation N+1, préparation N, carte N−1 : le traceur ne bloque aucun des trois (D3). Le processeur ne
lit jamais un résultat de la carte dans l'image (D13).

## 6. Mémoire

| Ressource | Taille (vue de 3 840 × 2 160) | Durée de vie |
|-----------|-------------------------------|--------------|
| somme et poids, deux demi-plans | 3 plans × 16 octets × 8,3 M pixels ≈ 398 Mo | tant que la trace vit |
| données du débruiteur (albédo, normale, profondeur, vitesse) | 20 octets par pixel (albédo 8, normale en octaèdre 4, profondeur 4, vitesse 4) ≈ 166 Mo | tant que la trace vit |
| plans par classe et par groupe | 16 octets × pixels × plans choisis | demandés par le film seulement |
| files du front d'onde | taille d'un lot × état d'un chemin (≈ 96 octets) | réservées au démarrage, taille d'un lot au plus |
| arbre de lumières | ≈ 64 octets par lumière | à vie du monde ; refait par branche |
| guidage | `pathtrace.guiding.memory_fraction` du budget lu de la carte | réservé à l'allumage |
| accumulations brutes gardées par l'étape `images` | sur disque, à côté des sorties de `367` ; en mémoire de carte : une plage de `2k + 1` images à la fois | film seulement |

Toutes ces tailles se calculent depuis la vue, les plans choisis et les faits de la carte. Aucune
allocation par image ni par échantillon (D4) ; essai `trace_allocates_nothing_per_frame`. Sous pression
mémoire, les plans facultatifs se refusent d'abord, et le statut le dit.

## 9. Surface de commande

### 9.1 Commandes

| Commande | Arguments | Résultat | Événement |
|----------|-----------|----------|-----------|
| `pathtrace.start` | `view`, `mode`, `geometry`, `planes` | numéro de trace | `pathtrace.started` |
| `pathtrace.stop` | `trace` | — | `pathtrace.stopped` |
| `pathtrace.status` | `trace` | avancement, bruit, biais, chemin de traversée, manques de texture | — |
| `pathtrace.render` | `view`, `mode`, `samples_max`, `noise_flip`, `path` | fichier EXR et métadonnées | `pathtrace.render_done` |
| `pathtrace.compare` | `view`, `level`, `isolate`, `path` | rapport HDR-FLIP global et par classe, carte d'écart | `pathtrace.compare_done` |
| `pathtrace.split_view` | `view`, `on`, `position`, `show_flip` | — | — |
| `pathtrace.debug_view` | `view`, `kind` (`samples`, `noise`, `light_count`, `bounce_count`, `guiding`, `cost`) | — | — |
| `pathtrace.denoise.run` | `input`, `backend`, `path` | image débruitée par le réseau en U | `pathtrace.denoise_done` |
| `pathtrace.denoise.compare` | `input`, `backends` | HDR-FLIP de chaque réalisation contre la référence | `pathtrace.denoise_compare_done` |

Le travail de film choisit le traceur par son réglage de rendu (`367`) ; aucune commande à part.

### 9.2 Événements

`pathtrace.started`, `pathtrace.step` (à chaque palier : échantillons, bruit), `pathtrace.converged`,
`pathtrace.reset` (avec la sorte de changement, §3.10), `pathtrace.stopped`, `pathtrace.render_done`,
`pathtrace.compare_done`, `pathtrace.denoise_done`, `pathtrace.denoise_compare_done`.

### 9.3 Exemples

```text
pathtrace.compare {view: "main", level: "high", isolate: "lighting", path: "out/compare-hall"}
→ {flip_mean: 0.061, flip_p95: 0.19, per_class: {indirect_diffuse: 0.044, ...}, reference_noise: 0.009}

pathtrace.render {view: "main", mode: "reference", noise_flip: 0.005, path: "out/hall-ref.exr"}
```

Les chiffres des exemples sont des formes, pas des mesures.

### 9.4 Réglages

Tous déclarés par le mécanisme de `163`, au groupe `capture` de `369`. Origine des défauts : « à mesurer »
veut dire une première valeur raisonnée, fixée ensuite par le banc nommé.

| Réglage | Défaut | Origine | Rôle |
|---------|--------|---------|------|
| `pathtrace.mode` | `preview` dans la vue ; `reference` dans `pathtrace.render` | choix (§3.9) | mode |
| `pathtrace.geometry` | `same_as_view` | EX-3 | détail tracé |
| `pathtrace.samples.max` | 65 536 | à mesurer, `bench/trace-convergence` | arrêt par nombre |
| `pathtrace.stop.noise_flip` | 0,005 | à mesurer, même banc | arrêt par bruit |
| `pathtrace.adaptive.enabled` | vrai en `reference` et `film`, faux en `preview` | §3.5 | échantillonnage adaptatif |
| `pathtrace.adaptive.min_samples` | 16 | à mesurer | aucun pixel exclu avant |
| `pathtrace.rr.start_bounce` | 3 | à mesurer | début de la roulette russe |
| `pathtrace.bounces.safety_max` | 1 024 | sécurité ; atteint = signalé | plafond de sécurité |
| `pathtrace.subsurface.safety_max_steps` | 4 096 | sécurité | marche sous la surface |
| `pathtrace.volume.majorant_cell_m` | 0,5 | à mesurer | taille d'une case de majorant |
| `pathtrace.preview.clamp` | 64 (luminance relative à l'exposition) | à mesurer | plafond de l'aperçu seulement |
| `pathtrace.preview.denoise_steps` | `[1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024]` | §3.18 | paliers de débruitage |
| `pathtrace.batch.budget_ms` | 4,0 dans la vue ; 200 hors de la vue | à mesurer | budget d'un lot |
| `pathtrace.film.firefly_reweight` | faux | §3.6 | repondération des lucioles |
| `pathtrace.spectral` | faux | §3.8 | mode spectral |
| `pathtrace.guiding.enabled` | faux | §3.5, `bench/trace-guidage` | guidage |
| `pathtrace.guiding.memory_fraction` | 0,02 | à mesurer | mémoire du guidage |
| `pathtrace.sort` | `auto` (`classify` ou `hardware`) | table des chemins | tri des rayons |
| `pathtrace.multi_gpu` | `auto` | DEC-141 | plusieurs cartes |
| `pathtrace.compare.isolate` | `lighting` | §3.2 | comparaison |
| `pathtrace.compare.noise_ratio` | 0,25 | §3.14 | règle du bruit |
| `pathtrace.compare.history_frames` | lu de `032` | `032` | attente du temps réel |
| `pathtrace.denoise.backend` | `unet_shader` | Q-A | réalisation du réseau en U |
| `pathtrace.denoise.precision` | `half` | à mesurer, `bench/trace-debruitage` | précision du réseau |
| `pathtrace.film_filter.enabled` | vrai en `film` | §3.17 | étape `denoise` du film |
| `pathtrace.film_filter.radius_frames` | 2 | à mesurer, `bench/trace-debruitage` | `k`, recouvrement des plages |
| `pathtrace.film_filter.search_radius_px` | 7 | à mesurer | voisinage cherché autour du point reprojeté |
| `pathtrace.denoise.parity_flip` | 0,01 | à mesurer | accord des deux réalisations du réseau en U |

**Un seul espace de réglages pour le débruitage temps réel.** L'aperçu qui bouge suit les réglages du
cadre de `022` (`gi.denoise.*`, mode `path_traced`) ; ce design n'en déclare aucun de plus.

**Constantes gardées en dur, et pourquoi.** Le nombre de classes de chemins (liste fermée, une énumération)
et le nombre de longueurs d'onde par chemin en mode spectral (quatre, forme de la méthode). Rien d'autre.

### Dans l'éditeur

Voir le sommaire `003`, section « Dans l'éditeur ».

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
| **Vue en tracé de chemins** | montrer l'image de référence calculée par rayons | à la demande | personne | oui | tout | spec 375 (issue 331) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Tracé de chemins** | permettre une image exacte et lente | non | projet | oui | tout | spec 375 (issue 341) |
| **Nettoyage du bruit des rayons** | choisir le programme et la taille des morceaux | auto | projet, plateforme | oui | tout | spec 375 (issue 341) |
| **Tracé de chemins, valeurs avancées** | choisir rebonds, échantillons, bornes de clarté et nettoyage | selon l'usage | projet, scène | oui | tout | spec 375 (issue 341) |
