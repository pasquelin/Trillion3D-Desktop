# interface en jeu — 4. API publique ; 9. Surface de commande et réglages ; 10. Dépendances ; 12. Tests ; 13. Écarts et questions ; 14. Lots
Index : [039-interface-en-jeu-sommaire-et-validation.md](039-interface-en-jeu-sommaire-et-validation.md)

## 4. API publique

Esquisses de signatures. Aucun générique dans une API publique entre crates (D14) : traits objets,
tranches, types concrets. `t3dd_ui` ne nomme aucun type de `t3dd_controls` (aucun cycle, partie 040,
§3.1) : il emploie `InputRecord` de `t3dd_input`, `Rect` de `t3dd_math`, `Icon` et `ShapedLine` de
`t3dd_ui_text`. `Event`, `Key`, `Mods`, `Intent` et les enums par famille restent dans `t3dd_controls`,
qui les traduit une fois (`widgets/ui_bridge.rs`).

```rust
// t3dd_ui — le monde d'interface
pub struct UiRoot(EntityHandle);
pub enum RootKind { Window(WindowId), PlayerView { window: WindowId, player: PlayerId },
                    Overlay { owner: UiRoot }, WorldPanel(EntityHandle), Offscreen }
pub struct RootInputs { pub size_px: [u32; 2], pub scale: Option<f32>, pub safe_area_px: Option<[u32; 4]>,
                        pub mirrored: Option<bool>, pub locale: Option<LocaleTag>, pub theme: Option<AssetHandle>,
                        pub player: Option<PlayerId> }
pub struct ElementKey(StableId);                    // identity inside its screen (scene document)
pub struct LaidOut { pub rect: math::Rect, pub clip: ClipState }

pub struct UiBuilder<'w> { /* writes one creation batch of the ECS */ }
impl UiBuilder<'_> {
    pub fn element(&mut self, key: ElementKey, control: &dyn ControlKind) -> ElementBuilder<'_>;
}

pub enum WatchSource<'a> {
    ComponentField { entity: EntityHandle, component: TypeId, field: &'a str },   // checked at open
    Setting(SettingKey), Document(DocumentKey), Topic(TopicKey), At(EngineInstant),
}
pub struct UiWatch { /* source, target element, property, last copy */ }

// the contract, in neutral types; t3dd_controls fills it through its bridge (009-editeur § 3.11)
pub struct RoutedInput<'a> { pub record: &'a InputRecord, pub at: Vec2, pub player: PlayerId }
pub struct ActionSlot(u16);                          // a case of the element's action table, bound to a command
pub enum ActionValue { None, Number(f64), Index(usize), Pair(usize, usize), Flag(bool), TextInState }
pub struct IntentOut { pub slot: ActionSlot, pub value: ActionValue }
impl IntentOut { pub const NONE: IntentOut = /* image of Intent::None */; }
pub trait UiControl {
    fn measure(&self, ask: &MeasureAsk) -> Size;
    fn paint(&self, painter: &mut Painter);
    fn event(&mut self, input: &RoutedInput<'_>, at: math::Rect) -> IntentOut;   // always an answer
    fn semantics(&self, out: &mut SemanticsOut);     // role, name key, state, value, rank, actions
}

pub struct Painter<'a> { /* instance reserve of the tile being written */ }
impl Painter<'_> {
    pub fn shape(&mut self, shape: &ShapeInstance);     // Box, Frame, NineSlice, Gradient, Line, Shadow…
    pub fn text(&mut self, line: &ShapedLine, at: Vec2, ink: PaletteSlot);
    pub fn icon(&mut self, icon: Icon, size_px: f32, at: Vec2, ink: PaletteSlot);   // t3dd_ui_text::icons::Icon (moved)
    pub fn image(&mut self, image: AssetHandle, rect: math::Rect, nine: Option<NineSlice>);
    pub fn effect(&mut self, shape: &ShapeInstance, effect: UiEffectId, params: &[f32]);   // §3.9 bis; params.len() <= ui.draw.effect_params_max
}
pub struct UiEffectId(AssetId);                      // asset of kind `ui_effect`, resolved at load

pub struct WakeLease { /* named; gives its request back on drop */ }
pub fn take_lease(ui: &UiHost, name: LeaseName) -> WakeLease;

pub trait UiDrawer: Send + Sync {                    // implemented by t3dd_ui_draw, set at install
    fn upload(&self, root: UiRoot, dirty: &[TileRange]);
    fn compose(&self, root: UiRoot, target: &ComposeTarget);
}

// t3dd_ui_text
pub struct ShapedLine { /* glyph run of the existing line cache */ }
pub struct GlyphCurves { /* curves and bands of one font, encoded off the image */ }
pub fn encode_curves(font: &FontData) -> Result<GlyphCurves, CurveError>;
pub fn break_lines(text: &str, content_locale: &LocaleTag, width_px: f32, out: &mut LineBreaks);
pub struct MessageForms { /* plural and choice forms read from a T3TX table */ }
pub struct StyleRun { pub start: u32, pub end: u32, pub style: u16 }          // index in the root's style table (§3.10 bis)
pub enum InlineKind { Icon(Icon), Image(AssetId) }
pub struct InlineObject { pub at: u32, pub kind: InlineKind, pub alt: TextKey }
pub struct RichText { /* final text, runs and inline objects, in a kept reserve */ }
impl MessageForms {
    pub fn format_rich(&self, key: TextKey, args: &MessageArgs, out: &mut RichText);   // no allocation once the reserve is warm
}

// t3dd_ui_access
pub trait Speech: Send + Sync {
    fn say(&self, text: &str, priority: SpeechPriority, interrupt: bool) -> Result<(), SpeechError>;
    fn stop(&self);
    fn voices(&self, out: &mut VoiceList);
    fn set_rate(&self, permille: u16);
}
```

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Tout se lit et se joue par commande ; un élément se nomme
par son chemin stable `<écran>/<clé>/…`. Domaine `ui` (T-UI-9) ; domaine `ui_access` pour tout ce que
le module `ui_access` déclare, commandes comme réglages, voix comprise. Les commandes d'entrée de la carte
(`input.*`) restent à `011-presentation`.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---|---|---|---|:---:|---|
| `ui.status` | — | modules pris, capacités (`ok`, `fallback`, `blocked`, raison), racines ouvertes | `observe` | non | — |
| `ui.stats.get` | `root?` | éléments, lignes sales par aspect, tuiles repeintes, instances, tirages, ms par sous-étape, `late_dirty`, `unrouted`, `over_budget`, `paper_white_source` | `observe` | non | — |
| `ui.tree.get` | `root`, `depth?`, `cursor?`, `limit?` | éléments : chemin, genre, rectangle, aspects sales, focus | `observe` | non | — |
| `ui.element.get` | `path` | toutes les propriétés, l'état du composant, le sens | `observe` | non | — |
| `ui.element.find` | `root`, `role?`, `name?`, `text?` | chemins | `observe` | non | — |
| `ui.element.set` | `path`, `property`, `value` | valeur avant, valeur appliquée | `control` | non | `ui.element.changed` |
| `ui.element.activate` | `path`, `player?` | intention rendue | `input` (même chemin qu'un appui) | selon l'action | `ui.element.activated` |
| `ui.element.act` | `path`, `action` (`copy`, `cut`, `paste`, `undo`, `redo`, `select_all`, `expand`, `collapse`, `sort`, `scroll_to`…), `args?` | résultat de l'action | `input` | selon l'action | `ui.element.changed` |
| `ui.list.select` | `path`, `ranges`, `mode` (`set`, `add`, `toggle`) | intervalles choisis, entrée active | `input` | non | `ui.element.changed` |
| `ui.screen.open` | `screen` (asset), `root?`, `player?` | racine | `control` | non | `ui.screen.opened` |
| `ui.screen.close` | `root` | — | `control` | non | `ui.screen.closed` |
| `ui.screen.list` | — | écrans ouverts, racines, joueurs | `observe` | non | — |
| `ui.root.list`, `ui.root.get` | `root?` | genre, entrées de mise en page, valeurs de la plateforme | `observe` | non | — |
| `ui.root.set` | `root`, `size_px?`, `scale?`, `safe_area_px?`, `mirrored?`, `locale?`, `theme?` | avant, après | `control` | non | `ui.root.changed` |
| `ui.focus.get` | `player` | chemin, origine (clavier, manette, pointeur, commande) | `observe` | non | — |
| `ui.focus.set` | `player`, `path` | avant, après | `input` | non | `ui.focus.changed` |
| `ui.nav.up`, `.down`, `.left`, `.right`, `.accept`, `.back`, `.next_group`, `.previous_group` | `player?` | élément atteint | `input` (commandes de la carte d'entrées, §3.14) | non | `ui.focus.changed` |
| `ui.input.mode.set` | `root`, `mode` (`game`, `ui`, `mixed`) | avant, après | `control` | non | — |
| `ui.cursor.get` | `window` | règle de verrou, règle de capture, racine qui l'a demandée, forme | `observe` | non | — |
| `ui.locale.set` | `root?`, `culture` | éléments salis | `control` | non | `ui.root.changed` |
| `ui.theme.set` | `theme` | tuiles salies | `control` | non | — |
| `ui.motion.play`, `ui.motion.stop` | `path`, `track` | — | `control` | non | — |
| `ui.leases.list` | — | baux : nom, racine, depuis quand | `observe` | non | — |
| `ui.debug.tiles` | `root`, `on` | — | `control` | non | — |
| `ui.text.runs.get` | `path` | texte final, segments (début, fin, style), objets en ligne (place, sorte, texte de remplacement), glyphes en couleur et leur chemin (`atlas`, `curves`) | `observe` | non | — |
| `ui.effect.list` | `root?` | effets employés : asset, pipelines par genre de forme, état (`ready`, `pending`, `refused` et code), animé ou non, éléments qui le portent | `observe` | non | — |
| `ui.capture` | `root`, `file?` | image du dessinateur de référence | `observe` | non | — |
| `ui.panel.list`, `ui.panel.get` | `entity?` | mode, taille, dernière peinture, tuiles sales | `observe` | non | — |
| `ui.panel.set` | `entity`, `mode?`, `pixels_per_meter?`, `max_repaint_hz?` | avant, après | `control` | non | — |
| `ui.aim.get` | `pointer` | panneau, élément, point, drapeaux | `observe` | non | — |
| `ui.aim.press`, `ui.aim.release`, `ui.aim.scroll`, `ui.aim.key` | `pointer`, `button` ou `delta` ou `key` | intention | `input` | non | `ui.element.activated` |
| `ui.captions.list` | `player?` | lignes affichées, locuteur, fin | `observe` | non | — |
| `ui.captions.push` | `text_key`, `speaker_key?`, `duration_ms`, `channel?` | ligne | `control` (essais, film) | non | `ui.caption.shown` |
| `ui_access.status` | — | clients connectés, adaptateur, voix, plateforme bloquée | `observe` | non | — |
| `ui_access.tree.get` | `root` | l'arbre accessible tel que le client le voit | `observe` | non | — |
| `ui_access.check` | `screen?` | problèmes : taille, contraste, composant muet, focus, atteinte, sous-titres | `observe` | non | — |
| `ui_access.speech.say` | `text_key` ou `text`, `interrupt?` | — | `control` | non | — |
| `ui_access.speech.stop` | — | — | `control` | non | — |
| `ui_access.speech.voices` | — | voix de la plateforme | `observe` | non | — |

**Les actions d'assistance** d'un lecteur d'écran deviennent `ui.element.activate`, `ui.focus.set`,
`ui.element.set` : le test de parité (T-PIL-3) vérifie que chaque action d'AccessKit a sa commande.
**Les gestes d'une personne** passent par la carte d'entrées puis par les mêmes commandes : rien n'est
seulement graphique.

## Réglages

Règle : `docs/regles/10-tout-reglable.md`. « Utilisateur » veut dire `writer = player` : le seul genre de
réglage qu'un jeu livré laisse changer au joueur (DEC-343). « À mesurer » : le banc nommé fixe le défaut ;
d'ici là, le lot pose la valeur du banc préparatoire et l'écrit au rapport.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---|---|---|---|---|---|:---:|---|
| `ui.scale.rule` | choix | jeu : `shorter_side` ; éditeur : `density` (§3.2) | 7 valeurs | — | projet, racine | immédiat | — |
| `ui.scale.reference_w`, `ui.scale.reference_h` | entiers | 1 920, 1 080 : la référence de XAG 101 | 320 à 7 680 | points | projet | immédiat | — |
| `ui.scale.min`, `ui.scale.max` | réels | à mesurer (`prep-ui-texte`) | 0,1 à 16 | facteur | projet | immédiat | — |
| `ui.scale.snap_steps` | entier | à mesurer (`prep-ui-texte`) ; 0 éteint | 0 à 16 | pas par unité | projet | immédiat | — |
| `ui.tiles.size_px` | entier | à mesurer (`prep-ui-couche`) | 16 à 1 024 | pixels | plateforme | rechargement | — |
| `ui.tiles.keep` | choix | à mesurer (`prep-ui-couche`) : `instances` ou `texture` | 2 valeurs | — | plateforme | rechargement | — |
| `ui.text.shaping` | choix | `full` : formation complète (EX-35, Q-19) ; `fast` n'est offert qu'après le banc `prep-ui-ecritures` et l'essai de parité par écriture | 1 valeur aujourd'hui, 2 ensuite | — | projet, et par texte (`TextBlock`) | immédiat (texte reformé) | — |
| `ui.text.curves_from_px` | réel | à mesurer (`prep-ui-texte`, DEC-191) | 0 à 512 | pixels | plateforme | immédiat | — |
| `ui.draw.gradient_stops_max` | entier | à mesurer (taille de l'instance, lot `interface-dessin-carte`) | 2 à 64 | arrêts | moteur | build | — |
| `ui.draw.effect_params_max` | entier | 8 (`reasoning:` deux couleurs ou quatre paires, sans dépasser la taille d'instance visée ; affiné par `prep-ui-shader-forme`) | 0 à 32 | réels | moteur | build | — |
| `ui.text.inline_em` | réel | 1,0 : une icône en ligne a la hauteur du texte | 0,25 à 4 | em | projet, et par objet | immédiat | — |
| `ui.text.inline_align` | choix | `baseline` | `baseline`, `center`, `top`, `bottom` | — | projet, et par objet | immédiat | — |
| `ui.text.color_palette` | choix ou entier | `auto` : palette `CPAL` claire ou sombre selon le thème | `auto`, 0 à 65 535 | — | projet, racine | immédiat (pages en couleur resalies) | — |
| `ui.text.color_atlas_page_px` | entier | à mesurer (`prep-ui-texte`) | 256 à 8 192 | pixels | plateforme | rechargement | — |
| `ui.draw.reference_tolerance` | entier | à mesurer (`gpu_and_reference_agree`) | 0 à 255 | niveaux par canal | moteur | immédiat | — |
| `ui.nav.angle_weight` | réel | à mesurer (`prep-ui-navigation`) | 0 à 100 | pixels par radian | projet | immédiat | — |
| `ui.input.mode` | choix | `mixed` pour une racine de jeu, `ui` pour une racine `Overlay` | 3 valeurs | — | racine | immédiat | — |
| `ui.cursor.lock` | choix | `while_captured` | 4 valeurs | — | projet, racine | immédiat | — |
| `ui.cursor.capture` | choix | `while_pressed` | 5 valeurs | — | projet, racine | immédiat | — |
| `ui.pointer.double_click_ms` | entier ou `auto` | `auto` : lu du système ; repli 500, le défaut de Windows (MS Learn, `SetDoubleClickTime`) | 50 à 5 000 (le plafond de Windows) | ms | utilisateur | immédiat | — |
| `ui.aim.range_m` | réel | à mesurer par le jeu d'exemple | 0,1 à 10 000 | m | projet, entité | immédiat | — |
| `ui.panel.pixels_per_meter` | réel | à mesurer (`prep-ui-monde`) | 16 à 8 192 | px/m | projet, entité | rechargement du panneau | — |
| `ui.panel.max_repaint_hz` | réel | 0 : la cadence de l'image (DEC-358) | 0 à 1 000 | Hz | projet, entité | immédiat | — |
| `ui.panel.mode` | choix | `Texture` | 3 valeurs | — | entité | immédiat | — |
| `ui.motion.drawer_s` | réel | 0,15 (spec) | 0 à 5 | s | projet | immédiat | — |
| `ui.motion.tab_drag_s` | deux réels | 0,05 et 0,1 (spec) | 0 à 5 | s | projet | immédiat | — |
| `ui.motion.frame_s` | réel | 0,25 (spec) | 0 à 5 | s | projet | immédiat | — |
| `ui.pause.hold_world_image` | booléen | faux (Q-25) | — | — | projet | immédiat | — |
| `ui.leases.enabled` | booléen | vrai : les baux demandent les images (§3.8) ; faux : l'interface redessine à chaque image, pour un essai ou une mesure (EX-38) | — | — | projet, session | immédiat | — |
| `ui.leases.slow_world_draw` | booléen | éditeur : vrai, un bail de geste ralentit le dessin du monde, jamais son pas (DEC-292 (3)) ; jeu : faux | — | — | projet, utilisateur | immédiat | — |
| `ui.edit.undo_levels` | entier | 99 | 1 à 100 000 | pas | projet, utilisateur | champ suivant | — |
| `ui.edit.undo_bytes` | entier | à mesurer (`edit_keystroke_allocates_nothing`) | 1 Kio à 64 Mio | octets | projet | champ suivant | — |
| `ui.captions.enabled` | booléen | vrai (DEC-358) | — | — | utilisateur | immédiat | — |
| `ui.captions.sounds` | booléen | à lire de la plateforme ; sinon faux (légendes à part) | — | — | utilisateur | immédiat | — |
| `ui.captions.size_px_1080` | entier | 46 (DEC-358, Game Accessibility Guidelines) | 46 à 200 | px à 1080p | utilisateur | immédiat | — |
| `ui.captions.background_opacity_permille` | entier | à mesurer (`prep-ui-sous-titres`) ; jamais 0 par défaut (DEC-358 : semi-opaque) | 0 à 1 000 | ‰ | utilisateur | immédiat | — |
| `ui.captions.max_chars` | entier | 40 (Game Accessibility Guidelines) | 10 à 200 | caractères | projet, utilisateur | immédiat | — |
| `ui.captions.max_lines` | entier | 2 (idem ; 3 par exception) | 1 à 3 | lignes | projet, utilisateur | immédiat | — |
| `ui.captions.speaker_names` | booléen | vrai (DEC-358) | — | — | utilisateur | immédiat | — |
| `ui.hdr.paper_white_nits` | réel ou `auto` | `auto` : lu (§3.12 bis) | 80 à 1 000 | nits | utilisateur, plateforme | immédiat | — |
| `ui.hdr.level`, `ui.hdr.decode`, `ui.hdr.blend_space` | réel, choix, choix | 1,0 ; `srgb` ; `linear` (à mesurer par `prep-ui-couche` sur EDR) | — | — | utilisateur | immédiat | — |
| `ui_access.text_scale_permille` | entier | 1 000, ou celui de la plateforme | 500 à 4 000 | ‰ | utilisateur | immédiat | — |
| `ui_access.reduce_motion` | booléen | lu de la plateforme (`platform.a11y.*`) | — | — | utilisateur | immédiat | — |
| `ui_access.high_contrast` | booléen | lu de la plateforme | — | — | utilisateur | immédiat | — |
| `ui_access.narration` | choix | `auto` : active si la plateforme la demande, ou sur Xbox si le réglage de plateforme n'est pas lu (XAG 106) ; `on` ; `off` | 3 valeurs | — | utilisateur | immédiat | — |
| `ui_access.announce_rank` | booléen | vrai (XAG 106) | — | — | utilisateur | immédiat | — |
| `ui_access.player` | joueur | le premier joueur local | — | — | utilisateur | immédiat | — |
| `ui_access.speech_rate_permille` | entier | 1 000 (débit de la voix du système) | 250 à 4 000 | ‰ | utilisateur | immédiat | — |
| `ui_access.first_screen` | asset ou rien | rien | — | — | projet | lancement | — |
| `ui_access.check.min_text_px_desktop` | réel | 18 : XAG 101, texte courant sur PC à 1080p | 8 à 200 | px à 1080p | projet, plateforme | immédiat (contrôle suivant) | — |
| `ui_access.check.min_text_px_console` | réel | 26 : XAG 101, texte courant sur console à 1080p | 8 à 200 | px à 1080p | projet, plateforme | immédiat (contrôle suivant) | — |
| `ui_access.check.min_text_contrast` | réel | 4,5 : WCAG 2.2, critère 1.4.3 (rapport de contraste du texte) | 1 à 21 | rapport | projet | immédiat (contrôle suivant) | — |

Réglages lus et non redéclarés : `frame.ui.budget_permille` (`002-boucle-d-image`), `window.scroll.pixels_per_line`
(`011-presentation`), `controls.look.*` (`009-editeur`), les lignes de la carte d'entrées (`input.*`).

Constantes gardées en dur :

| Constante | Valeur | Raison |
|---|---|---|
| nombre d'aspects | 6 (style, mise en page, texte, dessin, sens, choix) | forme du modèle, pas un comportement |
| nombre de primitives | celles du § 3.9, `Effect` compris | forme du nuanceur ; une primitive neuve est un changement de code |
| interface `UiEffect` d'un effet du jeu (§3.9 bis) | `shade(UiEffectInput) -> float4` | contrat entre le jeu et notre nuanceur ; un changement est une nouvelle version de la sorte `ui_effect` |
| interdiction des dérivées de forme dans les nuanceurs | — | brevet US 10,628,995 (§3.21) : une règle, pas un réglage |

## 10. Stack et dépendances

Le choix des bibliothèques suit DEC-102 (ce qu'elles savent faire, leur vitesse mesurée, ce que changer
coûterait). Les versions viennent du registre, lu le 2026-12-18.

| Besoin du moteur (et le chantier où il arrive) | Candidate A | Candidate B | Si cela manque : ce que coûte de le compléter |
|---|---|---|---|
| mise en page CSS avec recalcul partiel (P6, éditeur P3) | Taffy 0.17.0 : bloc, flexbox, grille, `mark_dirty`, mesure avec espace disponible — offert | une mise en page maison à arène — absent | « plié » et « caché » : à nous, dans nos types (§3.6) |
| formation et mise en lignes (P3, déjà employée) | Parley 0.14.0 et sa pile — offert | cosmic-text — non comparé ici : notre pile existe et est relue | — |
| coupure par langue du contenu | `icu_segmenter` 2.4.0 (`content_locale`) — offert | coupure de Parley seule — sans langue de contenu lue | — |
| accessibilité sur cinq systèmes | AccessKit 0.34 — offert, sous-arbres greffés | rien d'autre en Rust | consoles : lecteur intégré par `Speech` (§3.19) |
| voix | voix des plateformes derrière `Speech` | `prismer` (C++23, CMake), `tts` (2024) — rejetés (§11) | Apple, Android, Xbox : crate-frontière (ci-dessous) |
| oracle des courbes de glyphes | `libharfbuzz-gpu` en outil de test externe, jamais lié (DEC-360) | images de référence produites par notre atlas à haute définition, en repli (DEC-360) | — |

La licence se contrôle sur toute la chaîne, options retenues (DEC-061). Les chaînes complètes passent
par `cargo deny` **au lot** qui ajoute la dépendance ; une licence hors liste blanche arrête le lot.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|---|---|---|---|---|---|
| `taffy` | =0.17.0 | `flexbox`, `grid`, `block_layout` (sans la « grille en voies ») | MIT | à lire par `cargo deny` au lot `interface-mise-en-page` | admise si la chaîne passe |
| `parley`, `fontique` | =0.14.0 | celles d'aujourd'hui | Apache-2.0 OU MIT | HarfRust (MIT), Skrifa 0.50 (MIT OU Apache-2.0), ICU4X 2.4 (Unicode-3.0) : toutes dans la liste blanche | admise |
| `skrifa` | =0.50.0 | — | MIT OU Apache-2.0 | — | admise |
| `icu_segmenter` | =2.4.0 | données compilées | Unicode-3.0 | ICU4X (Unicode-3.0) | admise |
| `accesskit`, `accesskit_winit` et adaptateurs | 0.34.x | adaptateurs par plateforme | MIT OU Apache-2.0 | sous Linux, `zbus` et `atspi` ; à lire par `cargo deny` au lot `interface-accessibilite` | admise si la chaîne passe |
| `windows` (synthèse vocale WinRT) | celle du dépôt | `Media_SpeechSynthesis`, `Media_Core`, `Storage_Streams` | MIT OU Apache-2.0 | — | admise |
| `objc2-avf-audio`, `dispatch2` | celles des crates `objc2` et `dispatch2` du dépôt | `AVSpeechSynthesis` | MIT (famille `objc2`) ; `dispatch2` déjà admise par `t3dd_metal_bridge` | `objc2` | admise, dans la crate-frontière seule |
| `jni` | à lire au lot `interface-voix` | — | MIT OU Apache-2.0 [à vérifier au lot par `cargo deny`] | à lire | admise si la chaîne passe |
| `libharfbuzz-gpu` | 15.2.0 | — | « Old MIT » | — | **jamais liée** (DEC-360) : outil de test externe, lancé là où il est installé |

### Frontières non Rust

Aucun `unsafe` dans `t3dd_ui`, `t3dd_ui_text`, `t3dd_ui_draw`, `t3dd_ui_access`. Une seule demande :

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|---|---|---|---|---|
| `t3dd_speech_bridge` | `AVSpeechSynthesizer` (macOS, iOS, iPadOS) ; `XSpeechSynthesizer` du GDK (Xbox) ; `TextToSpeech` d'Android (JNI) | 2026-12-18 : docs.rs `objc2-avf-audio` (`AVSpeechSynthesizer::speakUtterance` est `pub unsafe fn`) ; docs.rs `avspeechsynthesizer-rs` (son `speak` sûr appelle une fonction C dans un bloc `unsafe`) ; learn.microsoft.com, GDK `XSpeechSynthesizerCreate` et `XSpeechSynthesizerCreateStreamFromText` (API C, page du 2026-12-02) ; microsoft.github.io/windows-docs-rs (`SpeechSynthesizer` : méthodes sûres, d'où Windows **sans** frontière) ; brailcom/speechd `doc/ssip.texi` (protocole texte, d'où Linux **sans** frontière) | Apple : aucune enveloppe sûre publiée de `AVSpeechSynthesizer` ; la seule crate « sûre » cache le même `unsafe` derrière du C. Xbox : API C du kit, aucune liaison Rust sûre. Android : `TextToSpeech` n'est joignable que par JNI | Apple : créer un énoncé, parler, arrêter, lister les voix, **tous sur le fil principal** : `AVSpeechSynthesizer` n'est ni `Send` ni `Sync` ; le pont le crée sous `MainThreadMarker` et reçoit les demandes par une file bornée vidée par un bloc posté à la file principale (`dispatch2`) ; l'objet `Speech` rendu à `t3dd_ui_access` ne porte que cette file (partie 041, §3.19) ; Xbox : créer, choisir la voix, créer un flux depuis un texte, lire sa taille et ses données, fermer, sur une tâche de fond (jamais un fil sensible au temps) ; Android : `speak`, `stop`, `getVoices`, sur le fil que JNI attache |

DEC-360 accorde cette crate-frontière. L'agent qui conduit l'inscrit dans `tools/frontieres-autorisees.txt`
une fois ce dossier relu (DEC-086) ; d'ici là, les voix d'Apple, d'Android et de Xbox sont **bloquées et
visibles** (`ui_access.status`).

Bibliothèques tierces à `unsafe` interne : les adaptateurs d'AccessKit (appels aux API d'accessibilité
des systèmes), employés par egui ; `windows` (Microsoft) ; `arboard` (déjà retenu
par `011-presentation`).

## 12. Plan de tests et de mesures

**Les bancs.** Chaque banc publie la machine, la commande, le commit (règle 05). Machine de mesure du
moment : MacBook Pro M2 Max (Metal). Les autres chemins sont « conçus sans être mesurés ».

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---|---|---|---|
| EX-1, C-5 : écran immobile | 600 images, HUD clairsemé et menu plein, 1080p et 4K ; temps processeur de l'étape, octets envoyés, tirages | `prep-ui-couche` ; `idle_screen_reads_nothing` | 0 lecture, 0 octet, 0 sous-étape |
| EX-2, EX-3 : changement local | 10 000 liaisons, 1 % changent | `prep-ui-reactivite` | lectures à vide = 0 ; propagation publiée en µs |
| T-UI-2 : mise en page | 1 000, 10 000, 50 000 éléments ; 0, 1, 10 % changés ; 1, 2, 4 cœurs et tous | `prep-ui-mise-en-page` | 10 000 éléments à 1 % sous 1 ms (T-UI-2) ; zéro allocation |
| DEC-191 : texte | netteté à 12, 14, 16, 24, 48 px, à 100, 150, 200 % ; ms de la carte pour 5 000 glyphes, 1080p et 4K ; première apparition ; perspective et VR | `prep-ui-texte` (avant et après Parley 0.14) | fixe `ui.text.curves_from_px` ; aucun accroc au premier affichage |
| T-UI-3 : écritures | arabe, hébreu, hindi, thaï, chinois, japonais, coréen, emoji, mélange ; µs par 1 000 caractères ; exactitude | `prep-ui-ecritures` (avant et après) | aucune régression d'exactitude ; temps publié |
| §3.9 : nuanceur de forme | 10 000 boîtes ; erreur contre un rendu de référence à plusieurs échelles | `prep-ui-shader-forme` | erreur sous `ui.draw.reference_tolerance` |
| §3.9 bis : effets du jeu | 100 éléments, 10 effets, dont 5 animés ; tirages, ms de la carte, première apparition d'un effet | `prep-ui-shader-forme` (cas « effets ») | un tirage par effet et par tuile ; aucun accroc à la première apparition ; écran immobile sans effet animé : 0 image demandée |
| §3.10 bis : texte riche et emoji | 1 000 lignes à 5 segments et 2 icônes : µs de formation ; emoji `COLRv1` et `CBDT` à 16, 48, 200 px : netteté, première apparition | `prep-ui-ecritures` (cas « texte riche »), `prep-ui-texte` (cas « emoji ») | temps publié ; aucun accroc ; fixe `ui.text.color_atlas_page_px` |
| T-UI-7 : accessibilité | 20 000 lignes ; sans client, avec client ; poussée complète contre morceaux | `prep-ui-a11y` | 0 coût sans client ; défilement proportionnel aux lignes visibles |
| T-UI-9 : navigation | 10 000 dispositions ; propriétés (a), (b), (c) du §3.15 ; µs par déplacement | `prep-ui-navigation` | toutes les propriétés vraies |
| T-UI-11 : panneaux du monde | 1, 16, 64 panneaux, immobiles et animés ; ms de la carte ; scintillement sous la reconstruction temporelle | `prep-ui-monde` | immobiles : 0 peinture |
| §3.20 : sous-titres | taille, 40 × 2, contraste, locuteur hors champ | `prep-ui-sous-titres` | tous les contrôles passent sur les écrans d'exemple |
| D15, EX-18 : latence | touche injectée, date, première image qui la montre | `bench/ui-latence` | publiée ; au plus une image visée zéro |

**Les essais nommés** (dans leurs lots) : `idle_screen_reads_nothing`, `screen_open_is_one_batch`,
`screen_compiles_without_name_lookup`, `screen_reload_keeps_focus_and_scroll`, `ui_world_never_in_snapshot`,
`ui_step_allocates_nothing`, `ui_step_runs_on_workers`, `no_volatile_flag_exists`,
`switched_off_parts_cost_nothing`, `stack_split_fits_or_overflows`, `wrap_reads_width_at_split`,
`gpu_and_reference_agree`, `ui_shaders_take_no_shape_derivative`, `missing_glyph_never_blocks_image`,
`line_break_follows_content_locale`, `every_screen_survives_pseudo_locale`,
`key_after_menu_close_reaches_previous_owner`, `every_editor_key_is_a_map_row`,
`no_second_shortcut_table`, `edit_keystroke_allocates_nothing`, `scroll_step_allocates_nothing`,
`scroll_cost_is_visible_rows_only`, `paste_into_one_line_says_what_it_removed`,
`speech_backend_says_and_stops`, `captions_on_before_first_sound`, `mute_control_is_refused`,
`panel_at_rest_is_composed_not_painted`, `rich_text_formats_without_allocation`,
`inline_object_is_one_grapheme`, `foreground_layer_takes_run_ink`,
`color_glyph_never_rasterized_on_image_path`, `effect_pending_draws_palette_color`,
`effect_derivative_is_refused`, `still_effect_asks_no_image`, et le test de parité des commandes `ui.*` (T-PIL-3).

**Module au choix** (DEC-101) : `switched_off_parts_cost_nothing` prouve qu'éteint, rien ne tourne ;
le poids d'un jeu livré avec et sans `ui`, `ui_text`, `ui_access` est mesuré par `bench/temps-de-build`
et publié. **Exemple exécutable** : `examples/p6-interface` (menu, HUD lié à la vie d'une entité,
panneau du monde, sous-titres, navigation à la manette, narration).

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

| Écart | Coût | Quand il se ferme |
|---|---|---|
| `TipModel`, `MenuModel`, `AlertModel`, `IconId` demandés par la consigne n'existent pas dans le code ; ce design prend `Tip`, `MenuEntry`, `DialogWords`, `Icon` | aucun : ce sont les types réels | sans objet |
| la note de `t3dd_controls/src/widgets.rs` « pas d'anneau de focus » contredit DEC-292 (1) | une ligne de commentaire ; l'éditeur montre la marque **seulement** quand le focus vient du clavier ou de la manette (DEC-360) | lot `interface-champ-et-listes` |
| PlayStation : ni voix ni lecteur d'écran lus | la narration y est bloquée et visible | quand un kit est lu |
| couche du compositeur VR, Xbox, Android, iOS, Windows, Linux : conçus sans être mesurés | chiffres absents | à l'arrivée d'une machine de mesure (DEC-148) |
| `crates/t3dd_ui/Cargo.toml` et `tools/crates.tsv` nomment l'ancien design comme porte | la porte lirait l'ancien statut | lot `interface-socle` (table des crates ci-dessous) |
| la précision de `009-editeur` § 3.11 : seules les primitives de `paint` passent dans `t3dd_ui` ; les pièces de la charte restent | sans elle, un cycle `t3dd_ui` → `t3dd_controls` | écrite au texte de `009-editeur` par le lot `interface-dessin-reference` |

### 13.2 Risques

| Risque | Moyen de le lever |
|---|---|
| la montée de Parley 0.14 change des largeurs relevées par les essais de l'éditeur | banc avant et après (DEC-358) ; les essais liés à la police de macOS sont déjà marqués (`009-editeur` § 3.2) |
| les courbes aux petites tailles paraissent plus molles que l'atlas calé | les deux chemins de DEC-191 ; la frontière vient du banc |
| la lecture des brevets n'est pas un avis de droit | DEC-332 : la spec écarte elle-même chaque revendication (§3.21) ; aucun lot n'attend un juriste |
| `t3dd_scene::curve_eval` n'est pas encore écrit | le lot `interface-animations` attend `animation-evaluateur-de-courbes` ; les autres lots partent |
| la carte d'entrées n'a ni masque de modificateurs ni situation datée | demandes à `011-presentation` ; `interface-raccourcis-uniques` attend leur précision |
| AccessKit avec client : coût réel inconnu en mode retenu | `prep-ui-a11y` avant le lot de passage des listes |

### 13.3 Ce que ce design demande aux autres specs

Chaque demande s'écrit dans le texte de la spec visée, sur la branche du lot qui la porte (DEC-322).

| Spec | Demande | Lot qui en a besoin |
|---|---|---|
| `011-presentation` (validée) | (a) un masque de modificateurs par ligne de la carte ; (b) une situation datée, appliquée aux enregistrements postérieurs à sa date ; (c) le rectangle de composition de la méthode de saisie par commande, s'il manque ; (d) délai et distance du double-clic, taille du curseur par densité, lus sous macOS et Linux ; (e) une forme de curseur en image ; (f) la liste des formats du presse-papiers sans lire le contenu ; (g) le blanc de papier sous Linux quand le compositeur le donne ; (h) les faits de plateforme « sous-titres demandés » et « lire pour moi » | `interface-raccourcis-uniques` (a, b) ; `interface-entrees-focus` (b, d, e) ; `interface-champ-et-listes` (c, f) ; `interface-dessin-carte` (g) ; `interface-accessibilite` (h) |
| `009-editeur` (validé) | (a) la table `KEYS`, `Shortcuts` et `editor.shortcut.set` passent dans la carte d'entrées ; `Hand` pose des situations ; (b) la marque de focus au clavier (DEC-292 (1)) ; (c) le panneau « Interface » et la page « Touches » ; (d) le passage des composants suit le contrat du §3.5, `semantics` compris | `interface-raccourcis-uniques`, `interface-champ-et-listes`, `interface-inspection-editeur`, `interface-passage-*` |
| `020-audio` | **accordé** (sa partie 011, « Demandes reçues ») : `audio.line_started`, `audio.line_ended`, `audio.caption`, `caption_key` de `SoundEventDef`, bus `narration`, `AudioPlay::open_stream(bus, rate, channels) -> PcmStreamWriter`. **Reste demandé** : le lecteur WAV de l'import (partie 015, étape « Import ») comme fonction de `t3dd_audio` appelable en jeu, pour décoder en PCM le flux de la voix de Windows et de Xbox | `interface-sous-titres`, `interface-voix` |
| `018-registre-et-preparation-des-assets` | confirmer que la forme des messages de `T3TX` est celle de Fluent (T-UI-10) ; les courbes de glyphes (`GlyphCurves`) comme donnée cuite d'une police, en option ; le balisage du texte riche lu par le cuiseur des traductions, ses tables (segments, objets en ligne) dans `T3TX`, et le code `ui.text.markup_invalid` (§3.10 bis) ; la sorte `ui_effect` (§3.9 bis) | `interface-texte-ecritures`, `interface-courbes-glyphes`, `interface-texte-riche`, `interface-effets` |
| `013-shaders-et-pipelines` (validé) | la sorte de module `ui_effect` : liée au nuanceur de forme par la spécialisation à l'édition des liens de Slang, un pipeline par genre de forme à l'inventaire ; refus de `fwidth`, `ddx`, `ddy` explicites dans ce module (`ui.effect.derivative_refused`, §3.21) | `interface-effets` |
| `019-animation` | le lot `animation-evaluateur-de-courbes` avant `interface-animations` | `interface-animations` |
| `024-ombres-ciel-et-image` | la composition de l'interface dans la passe finale, après la mise à l'échelle, au blanc de papier ; les panneaux `DirectCurves` dessinés après la reconstruction | `interface-dessin-carte`, `interface-panneaux-du-monde` |
| `032-image-temporelle-et-montee-en-resolution` | un panneau en mode `Texture` donne ses vecteurs de mouvement comme une surface | `interface-panneaux-du-monde` |
| `023-jeu-livre-au-joueur` | le crédit de Slug dans les mentions livrées ; les réglages `ui.captions.*` et `ui_access.*` dans la liste blanche du joueur | `interface-courbes-glyphes`, `interface-sous-titres` |
| `009-editeur` § 3.11 (précision) | seules les primitives de `paint` passent dans `t3dd_ui` ; les pièces de la charte, qui lisent `Look`, restent dans `t3dd_controls` ; le pont `widgets/ui_bridge.rs` porte la traduction des intentions (partie 040, §3.1, §3.5) | `interface-dessin-reference`, `interface-passage-*` |
| `365-outils-de-debogage` | le module `ui_debug` (mode immédiat), hors de ce design | — |
| `027-physique` | la requête de rayons existante sert le pointeur de visée ; aucune demande neuve | `interface-panneaux-du-monde` |

### 13.4 Questions pour le mainteneur

Aucune question ouverte. Les quatre questions du premier rendu sont tranchées :

| Question | Réponse | Où |
|---|---|---|
| juriste avant les lots de navigation et de nuanceurs | DEC-332 : la spec écarte elle-même les revendications ; aucun lot n'attend | §3.21 ; table des lots |
| crate-frontière de la voix | DEC-360 : `t3dd_speech_bridge` (Apple, Android, Xbox), dossier DEC-083 | §10 |
| marque de focus dans l'éditeur | DEC-360 : seulement quand le focus vient du clavier ou de la manette (DEC-292) | §3.15 |
| oracle des glyphes | DEC-360 : `libharfbuzz-gpu` en outil de test externe, jamais lié ; nos images de référence en repli | §3.10, §10 |

### 13.5 Ce qui n'a pas pu être vérifié

Le coût réel de Slug à 12–16 px ; le comportement de `Alignment::Justify` de Parley ; le contenu exact de
la fonction de mesure de Taffy ; le blanc de papier, le délai du double-clic et la taille du curseur
sous macOS et Linux ; le curseur personnalisé de winit 0.30 ; l'API de voix de PlayStation ; la chaîne
complète des licences de Taffy, d'AccessKit et de `jni` (au lot, par `cargo deny`) ; les événements de
composition de winit sous Android et iOS.

## 14. Découpage en lots

Chaque lot vit dans son arbre de travail git, sur sa branche (DEC-062). Deux lots ne possèdent jamais le
même fichier ; une **ligne partagée** est une ligne précise d'un fichier qu'un autre lot ou un autre
design possède, changée par le lot et relue par ce propriétaire. Le lot qui crée une crate possède son
`Cargo.toml` et son `src/lib.rs` ; les lots suivants y ajoutent leurs lignes `mod` et leurs lignes de
dépendance comme lignes partagées.

### 14.1 Les crates : `tools/crates.tsv` et `docs/regles/16-decoupage-en-crates.md`

Chaque ligne est écrite par le lot nommé, par `cargo xtask call dev.crate_skeleton.create` pour une crate
neuve (DEC-226) ; le même lot régénère `docs/regles/16-decoupage-en-crates.md` par
`cargo xtask call dev.crate_map.generate`, jamais à la main.

| Crate | Chantier | Couche | Design | Description (anglais) | Lot | Raison |
|---|:---:|:---:|---|---|---|---|
| `t3dd_ui` (ligne 67, existante) | P3 (gardé) | 4 | `…/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` (au lieu de `001-…`) | inchangée | `interface-socle` | l'éditeur (P3) passe sur elle (`009-editeur` § 3.11) ; ses lots de socle partent avant les lots des jeux ; la spec vit dans le dossier de P6, la crate reste livrée en P3 |
| `t3dd_ui_text` | P3 | 4 | idem | Text, glyphs, icons and the processor image of the interface: shaping, glyph atlas and exact glyph curves, line breaking by language, message forms. | `interface-texte-montee` | le texte de l'éditeur y passe |
| `t3dd_ui_draw` | P3 | 4 | idem | GPU drawing of the interface: instances, dirty tiles, shape and glyph shaders without derivatives, composition, world panels. | `interface-dessin-carte` | l'éditeur dessine par la carte à travers elle (`009-editeur` § 3.10) |
| `t3dd_ui_access` | P3 | 4 | idem | Accessibility of the interface: AccessKit tree on demand, assistive actions as commands, speech, accessibility checks. | `interface-accessibilite` | l'éditeur aussi est accessible (EX-25) |
| `t3dd_speech_bridge` | P6 | 2 | idem | Boundary crate to the speech synthesizers of Apple, Android and Xbox. | `interface-voix` | crate-frontière (DEC-360) ; couche des crates de plateforme, comme `t3dd_metal_bridge` (couche 2) ; seule `t3dd_ui_access` la lit |

La ligne `design` de `crates/t3dd_ui/Cargo.toml` passe à la même tête, dans `interface-socle`.

### 14.2 Les lots

| Lot | Contenu | Fichiers possédés | Lignes partagées | Dépend de | Critère de fin |
|---|---|---|---|---|---|
| `interface-texte-montee` | crée `t3dd_ui_text` ; **déplace** `canvas`, `numbers`, `icons`, `text`, `font`, `TextValues` (table de la partie 040, §3.1) ; renomme le traceur des icônes `IconTracer` ; monte Parley 0.14 et Skrifa 0.50 ensemble (DEC-358) | `crates/t3dd_ui_text/**` hors de `src/curves/**`, `src/breaks/**`, `src/messages/**`, `src/rich/**`, `src/color_glyphs/**` ; retire `crates/t3dd_controls/src/{canvas,numbers,icons,text,font}.rs`, `src/icons/**`, `src/text/**` | `Cargo.toml` du dépôt (lignes `parley`, `skrifa`, membre) ; `crates/t3dd_controls/src/lib.rs` (cinq `pub mod`) ; `crates/t3dd_controls/Cargo.toml` (dépendances) ; `crates/t3dd_controls/src/settings.rs` (`TextValues` et sa ligne de `SETTING_SETS`) ; `crates/t3dd_controls/src/widgets/test_kit.rs` (`filled_canvas`) ; lignes `use` des fichiers de `t3dd_controls` et `t3dd_editor` qui lisent ces modules ; `tools/crates.tsv` (ligne `t3dd_ui_text`) ; `docs/regles/16-…` (régénéré) | design validé | tous les essais déplacés passent ; `prep-ui-ecritures` et `prep-ui-texte` publiés avant et après |
| `interface-socle` | monde d'interface, racines, éléments, aspects, veilles, baux, écrans, contrat neutre (`UiControl`, `RoutedInput`, `IntentOut`), commandes `ui.status`, `ui.stats.get`, `ui.tree.get`, `ui.element.*`, `ui.screen.*`, `ui.root.*`, `ui.leases.list`, `ui.capture` ; réglages `ui.scale.*`, `ui.leases.*`, `ui.pause.*` | `crates/t3dd_ui/**` hors des dossiers des autres lots (`src/layout/**`, `src/paint/**`, `src/route/**`, `src/focus/**`, `src/nav/**`, `src/aim/**`, `src/motion/**`, `src/captions/**`, `src/world_panels/**`) ; dont `crates/t3dd_ui/Cargo.toml` et `src/lib.rs` | `tools/crates.tsv` (ligne 67 : design) ; `docs/regles/16-…` (régénéré) | `interface-texte-montee` | `idle_screen_reads_nothing`, `screen_open_is_one_batch`, `ui_world_never_in_snapshot`, `ui_step_allocates_nothing`, `prep-ui-reactivite` ; `dev.crate_graph.check` sans cycle |
| `interface-bancs-preparatoires` | bancs `prep-ui-*` sans le code des lots, pour fixer les défauts « à mesurer » | `bench/prep-ui-*/**`, `bench/ui-latence/**` | — | `interface-socle` | chaque banc tourne et publie machine, commande, commit |
| `interface-mise-en-page` | Taffy derrière `LayoutRules`, murs, plié, caché, grille réactive, découpe, miroir début et fin | `crates/t3dd_ui/src/layout/**` | `Cargo.toml` du dépôt (ligne `taffy`) ; `crates/t3dd_ui/Cargo.toml` (dépendance) ; `crates/t3dd_ui/src/lib.rs` (`mod layout`) | `interface-socle` | `stack_split_fits_or_overflows`, `wrap_reads_width_at_split`, `prep-ui-mise-en-page` |
| `interface-texte-ecritures` | coupure par langue du contenu, justification, lecteur des messages, `ui.text.shaping`, pseudo-localisation | `crates/t3dd_ui_text/src/breaks/**`, `src/messages/**` | `Cargo.toml` du dépôt (ligne `icu_segmenter`) ; `crates/t3dd_ui_text/Cargo.toml`, `src/lib.rs` (`mod breaks`, `mod messages`) | `interface-texte-montee` | `line_break_follows_content_locale`, `every_screen_survives_pseudo_locale` |
| `interface-dessin-reference` | **déplace** les primitives de `widgets/paint.rs` dans `t3dd_ui::paint::reference` ; pont des composants (traduction `RoutedInput` → `Event`) ; enveloppe de l'ancien contrat ; précision au texte de `009-editeur` § 3.11 | `crates/t3dd_ui/src/paint/**`, `crates/t3dd_controls/src/widgets/paint.rs` (réduit aux pièces de la charte), `widgets/pixel_contract.rs`, `widgets/ui_bridge.rs` (neufs) | `crates/t3dd_controls/src/widgets.rs` (lignes `mod`, `use`) ; `crates/t3dd_ui/src/lib.rs` (`mod paint`) ; texte de `009-editeur` § 3.11 | `interface-socle` | essais au pixel des composants inchangés |
| `interface-dessin-carte` | crée `t3dd_ui_draw` : instances, tuiles, palette, nuanceurs sans dérivée, composition au blanc de papier | `crates/t3dd_ui_draw/**` hors de `src/curves/**`, `shaders/curves/**`, `src/world/**`, `src/effects/**`, `shaders/effects/**`, `src/color_glyphs/**` ; dont son `Cargo.toml` et `src/lib.rs` | `tools/crates.tsv` (ligne `t3dd_ui_draw`) ; `Cargo.toml` du dépôt (membre) ; `docs/regles/16-…` (régénéré) | `interface-dessin-reference` ; lots validés du graphe de rendu et des nuanceurs ; passe finale de `024` | `gpu_and_reference_agree`, `ui_shaders_take_no_shape_derivative`, `prep-ui-couche`, `prep-ui-shader-forme` |
| `interface-courbes-glyphes` | encodeur Slug en Rust, nuanceur des courbes à échelle prise au sommet, repli du glyphe absent, crédit | `crates/t3dd_ui_text/src/curves/**`, `crates/t3dd_ui_draw/src/curves/**`, `crates/t3dd_ui_draw/shaders/curves/**` | `crates/t3dd_ui_text/src/lib.rs` (`mod curves`) ; `crates/t3dd_ui_draw/src/lib.rs` (`mod curves`) ; mentions livrées du jeu (`023`) | `interface-texte-montee`, `interface-dessin-carte` | `missing_glyph_never_blocks_image`, `ui_shaders_take_no_shape_derivative`, `prep-ui-texte` |
| `interface-entrees-focus` | routage, modes, curseur et capture, focus par joueur, portées, navigation par liens et score, fermeture des couches, commandes `ui.nav.*`, `ui.focus.*`, `ui.input.mode.set`, `ui.cursor.get` | `crates/t3dd_ui/src/route/**`, `src/focus/**`, `src/nav/**` | `crates/t3dd_ui/src/lib.rs` (trois `mod`) | `interface-mise-en-page` ; lot `entrees-L2` de `011-presentation` ; demandes (b), (d), (e) | `key_after_menu_close_reaches_previous_owner`, `prep-ui-navigation`, `bench/ui-latence` |
| `interface-raccourcis-uniques` | la table `KEYS` de l'éditeur devient des lignes de la carte ; `Hand` pose des situations ; page « Touches » | `crates/t3dd_editor/src/hand.rs` | `crates/t3dd_editor/src/command.rs` (`KEYS`, `Shortcuts`, `editor.shortcut.set` retirés) ; `crates/t3dd_editor/src/config.rs` (page « Touches ») | `interface-entrees-focus` ; demandes (a), (b) à `011-presentation` | `every_editor_key_is_a_map_row`, `no_second_shortcut_table` |
| `interface-champ-et-listes` | champ : annulation par opérations, composition, `Edited::Trimmed` et `Intent::PasteTrimmed` ; listes : sélection en intervalles, arbre par branche ; tableau : EX-44 ; marque de focus ; **et le passage de ces fichiers** au contrat neutre | `crates/t3dd_controls/src/widgets/edit.rs`, `scroll.rs`, `tree.rs`, `table.rs`, `focus_mark.rs` (neuf), et leurs essais | `crates/t3dd_controls/src/widgets.rs` (variante `PasteTrimmed` d'`Intent`, `mod focus_mark`, note « pas d'anneau ») | `interface-texte-montee`, `interface-dessin-reference` ; demandes (c), (f) | `edit_keystroke_allocates_nothing`, `scroll_cost_is_visible_rows_only`, `paste_into_one_line_says_what_it_removed` |
| `interface-animations` | pistes par `t3dd_scene::curve_eval`, ressort, réduction des mouvements, `ui.motion.*` | `crates/t3dd_ui/src/motion/**` | `crates/t3dd_ui/src/lib.rs` (`mod motion`) | `interface-socle` ; `animation-evaluateur-de-courbes` (`019`) | essais de pistes à l'horloge ; réduction des mouvements |
| `interface-accessibilite` | crée `t3dd_ui_access` : arbre à la demande, morceaux, sous-arbres greffés, actions en commandes, contrôles XAG à seuils réglables, `ui_access.*` | `crates/t3dd_ui_access/**` hors de `src/speech/**` ; dont son `Cargo.toml` et `src/lib.rs` | `tools/crates.tsv` (ligne `t3dd_ui_access`) ; `Cargo.toml` du dépôt (membre, `accesskit`) ; `docs/regles/16-…` (régénéré) | `interface-entrees-focus` ; demande (h) | `prep-ui-a11y`, `mute_control_is_refused`, `ui_access.check` en CI |
| `interface-voix` | trait `Speech` ; Windows et Linux sûrs ; Apple, Android, Xbox par la frontière ; flux WAV décodé en PCM vers `PcmStreamWriter` | `crates/t3dd_ui_access/src/speech/**` ; crée `crates/t3dd_speech_bridge/**` | `crates/t3dd_ui_access/Cargo.toml`, `src/lib.rs` (`mod speech`) ; `tools/crates.tsv` (ligne `t3dd_speech_bridge`) ; `Cargo.toml` du dépôt (membre, `jni`, `objc2-avf-audio`) ; `docs/regles/16-…` (régénéré) ; `tools/frontieres-autorisees.txt` (par l'agent qui conduit) | `interface-accessibilite` ; DEC-360 ; bus `narration` et lecteur WAV de `020` | `speech_backend_says_and_stops` |
| `interface-sous-titres` | file des sous-titres sur `audio.line_started`, `audio.line_ended`, `audio.caption` ; ligne `CaptionLine` écrite d'emblée au contrat neutre ; `ui.captions.*` | `crates/t3dd_ui/src/captions/**`, `crates/t3dd_controls/src/widgets/caption.rs` | `crates/t3dd_controls/src/widgets.rs` (`mod caption`) ; `crates/t3dd_ui/src/lib.rs` (`mod captions`) | `interface-socle`, `interface-dessin-reference` ; événements de `020` | `captions_on_before_first_sound`, `prep-ui-sous-titres` |
| `interface-panneaux-du-monde` | trois modes, pointeur de visée, utilisateur virtuel, sous-arbre greffé, `ui.panel.*`, `ui.aim.*` | `crates/t3dd_ui/src/world_panels/**`, `src/aim/**`, `crates/t3dd_ui_draw/src/world/**` | `crates/t3dd_ui/src/lib.rs` (deux `mod`) ; `crates/t3dd_ui_draw/src/lib.rs` (`mod world`) | `interface-dessin-carte`, `interface-entrees-focus`, `interface-accessibilite` | `panel_at_rest_is_composed_not_painted`, `prep-ui-monde` |
| `interface-passage-<famille>` (un lot par famille) | le passage en place : `measure`, `paint(Painter)`, `semantics`, et la traduction de l'enum d'intention de la famille (`impl From<…> for IntentOut`) | les fichiers de la famille sous `crates/t3dd_controls/src/widgets/`, **hors de** `edit.rs`, `scroll.rs`, `tree.rs`, `table.rs`, `focus_mark.rs` (lot `interface-champ-et-listes`), `caption.rs` (lot `interface-sous-titres`), `paint.rs`, `pixel_contract.rs`, `ui_bridge.rs` (lot `interface-dessin-reference`) | — | `interface-mise-en-page`, `interface-dessin-carte`, `interface-accessibilite` | les essais de la famille passent inchangés ; aucun composant muet |
| `interface-inspection-editeur` | panneau « Interface », vue des tuiles, contrôle d'accessibilité dans le panneau Problèmes | `crates/t3dd_editor/src/ui_inspector.rs` (neuf) | `crates/t3dd_editor/src/panels.rs` (inscription du panneau) | `interface-socle`, `interface-dessin-carte`, `interface-accessibilite` | le panneau n'appelle que des commandes `ui.*` et `ui_access.*` |
| `interface-texte-riche` | balisage lu à la cuisson (lecteur dans `t3dd_ui_text`, appelé par le cuiseur de `018`), `format_rich`, segments vers `StyleRunBuilder`, boîtes en ligne, icônes de touche liées à la carte d'entrées, glyphes en couleur (`COLR`, `CPAL`, `CBDT`, `sbix`), pages d'atlas en couleur, `ui.text.runs.get`, réglages `ui.text.inline_*`, `ui.text.color_*` | `crates/t3dd_ui_text/src/rich/**`, `crates/t3dd_ui_text/src/color_glyphs/**`, `crates/t3dd_ui_draw/src/color_glyphs/**` | `crates/t3dd_ui_text/src/lib.rs` (`mod rich`, `mod color_glyphs`) ; `crates/t3dd_ui_draw/src/lib.rs` (`mod color_glyphs`) ; ligne du cuiseur des traductions de `018` | `interface-texte-ecritures`, `interface-courbes-glyphes`, `interface-dessin-carte` | `rich_text_formats_without_allocation`, `inline_object_is_one_grapheme`, `foreground_layer_takes_run_ink`, `color_glyph_never_rasterized_on_image_path`, `prep-ui-ecritures`, `prep-ui-texte` |
| `interface-effets` | genre `Effect`, interface `UiEffect`, sorte `ui_effect`, repli à la couleur de palette, bail des effets animés, `ui.effect.list`, `ui.draw.effect_params_max` | `crates/t3dd_ui_draw/src/effects/**`, `crates/t3dd_ui_draw/shaders/effects/**` | `crates/t3dd_ui_draw/src/lib.rs` (`mod effects`) ; texte de `013-shaders-et-pipelines` (sorte de module `ui_effect`) | `interface-dessin-carte` ; demande à `013` | `effect_pending_draws_palette_color`, `effect_derivative_is_refused`, `still_effect_asks_no_image`, `prep-ui-shader-forme` (cas « effets ») |
| `interface-exemple` | `examples/p6-interface` | `examples/p6-interface/**` | `Cargo.toml` du dépôt (membre) | tous les lots ci-dessus | l'exemple tourne ; `tools/check.sh` passe |

Aucun lot n'attend un juriste : DEC-332 fait écarter les revendications par la spec elle-même (§3.21).
L'ordre suit `docs/specs/A-FAIRE-DANS-L-ORDRE.md` ; l'agent qui conduit inscrit ces lots dans la liste
avant leur départ.

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Éditeur, filtres d'affichage de la vue

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Interfaces posées dans la scène** | montrer ou cacher les panneaux d'interface en 3D | montrés | personne | oui | tout | spec 016 (issue 332) |

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Écran de chargement** | choisir images, textes, polices, ordre et durée de chaque fond | simple | projet | oui | tout | spec 016 (issue 338) |

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Langue au lancement** | choisir la langue et le pays | ceux du système | personne | non : lu au lancement | tout | (issue 340) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Textes et images de l'interface** | choisir la taille des réserves et les matières permises | auto | projet | oui | tout | spec 016 (issue 341) |

### Paliers de qualité et appareils

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Texte lisse par appareil** | choisir la finesse des lettres | auto | plateforme | oui | tout | spec 016 (issue 342) |

### Clavier, souris, manettes et écran tactile

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Boutons des menus** | choisir valider, annuler et les actions des menus | livrés | projet | oui | tout | spec 016 (issue 345) |
| **Pointeur à la manette** | choisir la vitesse et l'aspect du pointeur | moyenne | projet | oui | tout | spec 016 (issue 345) |

### Interface du jeu, sous-titres et langues

**But (issue 346), à prouver par un essai** : Le texte reste lisible sur tout écran et dans toute langue. Le joueur règle taille, sous-titres et langue.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Écran de référence** | choisir la taille pour laquelle l'interface est dessinée | 1920 × 1080 | projet | oui | tout | spec 016 (issue 346) |
| **Règle d'agrandissement** | choisir côté court, côté long, largeur ou hauteur | côté court | projet | oui | tout | spec 016 (issue 346) |
| **Courbe d'agrandissement** | choisir l'échelle pour chaque taille d'écran | droite | projet | oui | tout | spec 016 (issue 346) |
| **Échelle de l'interface** `ui.scale.rule` | choisir une échelle générale | 1 | projet, personne | oui | tout | spec 016 (issue 346) |
| **Écrans denses** | suivre la densité de l'écran | oui | projet | oui | tout | spec 016 (issue 346) |
| **Densité des lettres** | choisir la densité de rendu du texte | celle de l'écran | projet | oui | tout | spec 016 (issue 346) |
| **Lettres lisses à toute taille** | employer des lettres sans taille fixe | oui | projet | oui | tout | spec 016 (issue 346) |
| **Marque de sélection au clavier** | montrer jamais, au clavier ou toujours | au clavier | projet | oui | tout | spec 016 (issue 346) |
| **Curseurs** | choisir l'image de chaque curseur, du système ou dessinée | système | projet | oui | tout | spec 016 (issue 346) |
| **Validation d'un bouton** | choisir à l'appui ou au relâchement | relâchement | projet | oui | tout | spec 016 (issue 346) |
| **Styles par défaut** | choisir texte, bouton, bord, image et attente | livrés | projet | oui | tout | spec 016 (issue 346) |
| **Ordre des calques** | donner un ordre à chaque élément | ordre de création | projet | oui | tout | spec 016 (issue 346) |
| **Interface du jeu montrée** | montrer ou cacher l'interface pendant le jeu | montrée | personne | oui | tout | spec 016 (issue 346) |
| **Clavier de l'écran** | employer le clavier du système dans l'interface | oui | plateforme | oui | tout | spec 016 (issue 346) |
| **Écran d'aperçu** | choisir taille, sens, forme et échelle | écran de référence | personne | oui | tout | (issue 346) |
| **Contours et verrous** | montrer les contours et respecter les verrous | oui | personne | oui | tout | (issue 346) |
| **Déplacer place ou aspect** | déplacer dans la mise en page, ou l'image seule | mise en page | personne | oui | tout | (issue 346) |
| **Traduction dans l'aperçu** | montrer l'aperçu dans une langue | langue de l'éditeur | personne | oui | tout | (issue 346) |
| **Avis de compilation** | montrer ou fermer l'avis : erreurs, avertissements, jamais | erreurs | personne | oui | tout | (issue 346) |
| **Palette d'éléments** | choisir éléments montrés, favoris et sources | livrée | personne, projet | oui | tout | (issue 346) |
| **Fenêtres de l'éditeur d'interface** | montrer arbre, bibliothèque, animation et navigation | montrées | projet | oui | tout | (issue 346) |
| **Coût d'une interface contrôlé** | interdire les calculs à chaque image et les liens lents | prévenir | projet | oui | tout | (issue 346) |
| **Cadence des animations d'interface** | choisir les images par seconde | 20 | projet | oui | tout | (issue 346) |
| **Liens entre données et interface** | choisir les liens permis et leur moment | tous | projet | oui | tout | spec 016 (issue 346) |
| **Zoom d'une image** | adapter ou remplir | adapter | personne | oui | tout | (issue 346) |
| **Mise à jour de l'interface en direct** | montrer un changement pendant l'essai | non | personne | oui | tout | (issue 346) |
| **Sous-titres** | les allumer ou les éteindre | allumés | personne | oui | tout | spec 016 (issue 346) |
| **Sous-titres interdits** | retirer les sous-titres du jeu | non | projet | oui | tout | (issue 346) |
| **Aspect des sous-titres** `ui.captions.background_opacity_permille` | choisir taille, couleur, fond et modèle | moyen avec fond | projet, personne | oui | tout | (issue 346) |
| **Nom de qui parle** | montrer le nom dans les sous-titres | oui | personne | oui | tout | (issue 346) |
| **Texte pour les sons** | écrire les sons importants pour une personne sourde | éteint | personne | oui | tout | (issue 346) |
| **Taille du texte du jeu** | choisir la taille | 1 | personne | oui | tout | (issue 346) |
| **Contraste fort** | employer des couleurs très contrastées | non | personne | oui | tout | (issue 346) |
| **Lecture à voix haute** | faire lire les menus par le système | celui du système | personne | oui | tout | (issue 346) |
| **Mouvements réduits** | réduire tremblements, flou et clignotements | non | personne | oui | tout | (issue 346) |
| **Correction des couleurs du jeu** | corriger pour une vue différente | éteinte | personne | oui | tout | (issue 346) |
| **Langue du jeu** | choisir langue, pays et format | ceux du système | personne | oui | tout | spec 016 (issue 346) |
| **Textes ramassés** | choisir dossiers, fichiers et noms du ramassage | tout le projet | projet | oui | tout | (issue 346) |
| **Service de traduction** | choisir le service et garder sa clé hors du projet | aucun | projet, personne | oui | tout | (issue 346) |
| **Traduire en cliquant** | choisir un texte à l'écran et le traduire | non | personne | oui | tout | (issue 346) |
| **Fuseau horaire montré** | choisir le fuseau | celui du système | personne | oui | tout | (issue 346) |
| **Traduction bloquée** | bloquer le changement de langue pendant un contrôle | non | projet | oui | tout | (issue 346) |
| **Modèles de projet traduits** | donner nom et texte d'un modèle dans chaque langue | langue du système | projet | oui | tout | (issue 346) |
| **Dessin de l'interface, valeurs avancées** | choisir cache, regroupement et redessin partiel | auto | projet, plateforme | oui | tout | spec 016 (issue 346) |
| **Texte de l'interface, valeurs avancées** | choisir atlas, lettres et mise en page | auto | projet, plateforme | oui | tout | spec 016 (issue 346) |
| **Déplacement et défilement, valeurs avancées** | choisir inertie, vitesse et rang | livrés | projet, personne | oui | tout | spec 016 (issue 346) |
| **Menus du jeu, valeurs avancées** | choisir piles, boutons et appareil suivi | livrées | projet | oui | tout | spec 016 (issue 346) |
| **Zone sûre de l'écran** | choisir marges, forme et aperçu | celle de l'appareil | projet, plateforme | oui | tout | spec 016 (issue 346) |
| **Traduction, valeurs avancées** | choisir collecte, contrôle et langue d'essai | livrées | projet, personne | oui | tout | (issue 346) |

### Vidéo et média

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Page web dans le jeu** | permettre, borner la cadence et choisir les adresses sûres | non | projet | oui | tout | (issue 357) |
