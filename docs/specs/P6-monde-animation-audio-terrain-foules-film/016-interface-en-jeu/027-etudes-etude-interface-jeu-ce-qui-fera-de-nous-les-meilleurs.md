# Étude R&D — L'interface d'un jeu et de l'éditeur : architecture, texte, dessin, accessibilité — partie 2/2
Index : [etude-interface-jeu.md](025-etudes-etude-interface-jeu.md)

## 3. Ce qui fera de nous les meilleurs

**La combinaison** [inférence, sauf mention] :

1. Arbre **retenu dans l'ECS**, drapeaux sales par aspect (style, mise en page, texte, dessin,
   accessibilité), **abonnements** au lieu de sondages, un module de **débogage** immédiat éteint.
2. **Taffy** derrière nos types, nos frontières de recalcul, **mise en page coupée au repos**.
3. **Pile de texte Parley** (Fontique, HarfRust, Skrifa, ICU4X), mise en forme **sur tâche de
   fond** et mise en cache par contenu.
4. **Glyphes à deux chemins** : atlas « hinté » pour le corps de texte, **courbes exactes de la
   famille Slug** (brevet public depuis le 2026-03-17) pour tout le reste.
5. **Formes par instances** (une passe), courbes par le chemin des glyphes, **Vello en module**.
6. **Accessibilité d'origine** : modèle de données sémantique, arbre AccessKit à la demande,
   lecteur intégré sur console, réglages d'utilisateur lus de la plateforme, minimums XAG par
   défaut, contrôle automatique.
7. **Entrées** : navigation à arêtes explicites puis spatiale, focus par joueur, IME, tout en
   commandes.
8. **Localisation** : Fluent + ICU4X derrière nos types, droite à gauche par « début/fin ».
9. **Composition** : interface à la résolution de l'écran, au blanc de papier, après la mise à
   l'échelle.

**Pourquoi cela bat ce qui existe.** L'app de référence refait tout chaque image ; Unity retient mais
compose ses lots avec des limites de textures et de masques ; Godot a un texte en MSDF ou en
bitmap sans bascule intelligente, un lecteur d'écran expérimental ; les bibliothèques Rust
(egui, Iced, Masonry) n'ont ni notre multijoueur, ni notre pilotage, ni un budget d'image écrit.
Aucune ne combine les cinq : coût nul au repos prouvé, texte exact à toute échelle, arbre
accessible par défaut, interface dans le monde presque gratuite, interface pilotable
[inférence].

**Ce qui reste un pari, à mesurer** :

| Pari | Banc |
|------|------|
| un rendu hybride (atlas + courbes) bat chaque chemin seul en netteté et en coût | `prep-ui-texte` |
| Taffy plus drapeaux sales tient le budget de 1 ms pour 10 000 éléments avec 1 % de changement | `prep-ui-mise-en-page` |
| la couche en texture ou les instances conservées coûtent moins en énergie à 4K, 120 Hz | `prep-ui-couche` |
| `vello_gpu` assez stable pour les panneaux vectoriels de l'éditeur | `prep-ui-vecteurs` |
| un arbre accessible à la demande coûte zéro quand aucune technologie d'assistance n'est connectée | `prep-ui-a11y` |

---

## 4. Par plateforme

| Plateforme | Ce qui change pour l'interface | État |
|------------|-------------------------------|------|
| **macOS** (Metal) | VoiceOver par AccessKit ; polices système riches (Fontique l'énumère par CoreText depuis 2026) ; écrans denses, souvent 2× [source : Linebender 2026 Q1, `parley#536`] | seule plateforme mesurable ici |
| **iOS** | adaptateur AccessKit iOS 0.2.2 (jeune) ; clavier logiciel et IME : winit incomplet ; zones sûres | conçu sans être mesuré ; IME à vérifier |
| **Windows** | Narrator par UI Automation (adaptateur 0.35.2) ; lecture du réglage haut contraste et de l'échelle de texte du système ; ClearType libre de brevets | conçu sans être mesuré |
| **Linux** | AT-SPI (adaptateur 0.24.1), Orca ; polices selon la distribution (repli incertain) ; Wayland et X11 | conçu sans être mesuré |
| **Android** | adaptateur 0.9.1 (TalkBack) ; IME seulement avec GameActivity (winit) ; ppp de 100 à 600 : tailles en dp, échelle linéaire (XAG 101) ; polices système peu fiables | conçu sans être mesuré |
| **Web (export)** | pas d'arbre accessible AccessKit (« prévu »). L'export convertit l'arbre en éléments de page avec ARIA : c'est la voie de l'export (P8b), sans HTML dans le moteur natif | à étudier en P8b [non vérifié] |
| **Xbox, PlayStation, Switch** | manette seule, distance de salon (26 px à 1080p, XAG 101), zones sûres de télévision, lecteur d'écran **intégré** : AccessKit n'a pas d'adaptateur console ; les API de voix des kits sont confidentielles | chemin écrit, **bloqué visible** jusqu'au kit (DEC-142) |
| **Réalité virtuelle** (OpenXR, visionOS, Quest) | couches de compositeur, texte en courbes ou en texture mipmappée ; entrées par rayon, main, regard | module `xr` (T-XR) ; non mesuré |
| **Écrans** | 60 à 240 Hz et fréquence variable ; SDR, HDR10, scRGB ; densité de 1× à 3× ; échelle entière ou fractionnaire | l'atlas dépend de l'échelle : chemin courbes pour les échelles fractionnaires (§2.4) |
| **Sans carte graphique, tests** | `vello_cpu` + rendu CPU des courbes pour les captures et la CI | sans fenêtre (EX-15) |

---

## 5. Ce que les designs déjà écrits doivent prévoir, maintenant

Les designs de P1 sont dans `docs/design/`. Les sections ci-dessous sont celles que je
propose d'amender **avant leur validation** ; chaque point est une réserve, pas du code de
l'interface.

| Design | Section | Réserve proposée |
|--------|---------|------------------|
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | relations et suivi des changements | l'arbre d'interface est une relation parent-enfant de première classe (T-ECS-2) avec index inverse ; le suivi de changement est **par composant**, pour que l'interface s'abonne à un champ sans lire tout |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | opérations en masse | créer et détruire des écrans entiers depuis un modèle (T-ECS-3) : EX-8 de la spec |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | §3.12, horloge de l'interface ; ordre de la frame | une étape « interface » après la simulation, avant la présentation, avec un **budget en temps** réglable ; les tâches de mise en forme et de mise en page sont de fond ; **jamais** dans la photo du monde |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | §3.10 « L'interface est un client » | espace de noms `ui.*` réservé ; chaque élément a un **chemin stable** ; les actions d'assistance (activer, cocher, saisir) passent par les mêmes commandes ; test de parité |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | portées | une **portée « utilisateur »** (profil) distincte du projet, pour taille de texte, contraste, filtre de daltonisme, réduction de mouvement, sous-titres ; lue de la plateforme au premier lancement |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | modules (§3), mémoire | modules `ui`, `ui-texte`, `ui-accessibilite`, `ui-debogage`, `ui-vecteurs` ; une arène d'interface réinitialisée par étape (EX-4) |
| `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | document de scène | un écran d'interface est un **document** à identifiants stables (liaison, accessibilité, localisation) ; clés de texte, jamais de chaîne en dur |

---

## 6. Où le reste se range, chantier par chantier

Le détail en une ligne par chantier est en §9 ; ici, ce qui n'y tient pas.

- **P1** : les sept réserves de la §5 ; famille d'identifiants `T-UI` à ouvrir.
- **P2** : lecture des réglages système (échelle de texte, haut contraste, réduction de
  mouvement, lecteur d'écran actif, zones sûres) ; manette (`gilrs`), tactile, IME,
  presse-papiers ; HDR et blanc de papier (T-LAT-12) ; curseur matériel.
- **P3b** (cœur de l'étude) : le design `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` reprend la §3 ; les bancs
  `prep-ui-*` passent avant la validation (DEC-107).
- **P6b** : panneaux du monde (trois modes), liaison HUD par abonnements, lecteur intégré sur
  console, sous-titres, contrôles XAG automatiques.
- **P8b** : l'arbre devient des éléments de page avec ARIA ; polices, emoji, texte tracé.

---

## 7. Bancs de préparation à écrire avant de choisir (machine de mesure : M2 Max, Metal)

Chaque banc publie matériel, commande et commit (règle d'or DEC-148). Un seul à la fois.

| Banc | Question | Mesures |
|------|----------|---------|
| `prep-ui-mise-en-page` | Taffy plus drapeaux sales contre une mise en page maison à arène | 1 000, 10 000, 50 000 éléments ; 0 %, 1 %, 10 % modifiés ; µs par image ; allocations (zéro attendu) |
| `prep-ui-texte` | atlas « hinté » contre courbes exactes contre MSDF contre chemin Vello | netteté à 12, 14, 16, 24, 48 px et à 100 %, 150 %, 200 % d'échelle, comparée à un rendu de référence (erreur moyenne) ; ms GPU pour 5 000 glyphes à 1080p et 4K ; mémoire ; première apparition d'un glyphe |
| `prep-ui-ecritures` | mise en forme des écritures complexes | arabe, hébreu, hindi, thaï, chinois, japonais, coréen, emoji ; µs par 1 000 caractères ; exactitude contre une référence ; texte mélangé gauche-droite et droite-gauche |
| `prep-ui-couche` | instances conservées contre texture d'interface rafraîchie contre redessin complet | 1080p et 4K ; HUD clairsemé, menu plein ; énergie par image ; GPU ms ; écriture de mémoire |
| `prep-ui-vecteurs` | `vello_gpu`, `vello_cpu`, maillage `lyon` en cache, courbes exactes | 100 à 10 000 chemins ; stabilité et coût ; empreinte mémoire |
| `prep-ui-reactivite` | abonnements sur suivi de changement de l'ECS contre signaux | 10 000 liaisons, 1 % changent ; µs de propagation ; zéro lecture à vide |
| `prep-ui-a11y` | coût de l'arbre accessible, technologie connectée ou non | 10 000 éléments ; poussée complète, poussée incrémentale, aucun client |
| `prep-ui-monde` | panneaux du monde : texture sale seulement, courbes directes | 1, 16, 64 panneaux ; immobiles et animés ; scintillement en mouvement (variation image à image) |

Les bancs de plateforme absente (Windows, Linux, Android, iOS, consoles, XR) sont « conçus sans
être mesurés » jusqu'à une machine qui les porte. **Test, pas banc** : déterminisme de la
navigation spatiale, ordre de focus, contrôles de contraste et de taille XAG sur chaque écran.

---

## 8. Les dix recommandations

1. **Arbre retenu dans l'ECS, abonnements, jamais de sondage**, drapeaux sales par aspect ;
   mode immédiat seulement comme module de débogage éteint (DEC-030 confirmé).
2. **Taffy derrière nos types**, avec frontières de recalcul ; banc contre une mise en page maison
   avant de figer.
3. **Pile de texte Parley** (Fontique, HarfRust, Skrifa, ICU4X), toutes permissives, mise en forme
   sur tâche de fond, mise en cache par contenu.
4. **Glyphes à deux chemins** : atlas « hinté » pour le corps de texte, courbes exactes de
   la famille Slug pour le reste, depuis que son brevet est public (2026-03-17) ; MSDF écarté
   comme défaut.
5. **Formes par instances en une passe** ; icônes comme glyphes ; **Vello en module** facultatif
   (CPU pour les captures et les tests, GPU pour les panneaux vectoriels de l'éditeur).
6. **Accessibilité dans le modèle de données** : arbre AccessKit à la demande, lecteur intégré
   pour les consoles, réglages d'utilisateur, minimums XAG par défaut, contrôles automatiques.
7. **Navigation à arêtes explicites puis spatiale**, un focus par joueur, IME, tactile ; toute
   action est une commande à chemin stable.
8. **Localisation** par Fluent et ICU4X derrière nos types ; mise en page « début/fin » ;
   pseudo-localisation en contrôle.
9. **Interface composée à la résolution de l'écran, au blanc de papier, après la mise à
   l'échelle** ; couche gardée tranchée par banc (instances ou texture).
10. **Panneaux du monde à trois modes** (texture sale seulement, courbes directes, couche de
    compositeur en réalité virtuelle), coût nul au repos ; interface hors de la simulation.

---

## 9. Changements proposés, chantier par chantier

| Chantier | Changement en une ligne |
|----------|------------------------|
| **P1** `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | arbre d'interface en relation de première classe, suivi de changement par composant |
| **P1** `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | étape « interface » avec budget réglable, tâches de fond, hors de la photo |
| **P1** `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | espace `ui.*`, chemins stables, actions d'assistance par commandes |
| **P1** `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | portée « utilisateur » pour les réglages d'accessibilité |
| **P1** `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | modules `ui*`, arène d'interface, documents d'écran à identifiants stables |
| **P2** | réglages système, manette, tactile, IME, HDR et blanc de papier |
| **P3** | passe d'interface instanciée après la mise à l'échelle, shader de courbes réservé |
| **P3b** | design `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` : §3 et les huit bancs `prep-ui-*` avant la porte |
| **P4** | polices, icônes, courbes de glyphes cuites, tables de messages |
| **P6b** | panneaux du monde, HUD, lecteur sur console, sous-titres, contrôles XAG |
| **P7** | liaisons typées, sans script |
| **P8**, **P8b**, **P9**, **P9c**, **P11** | Vello en module ; conversion ARIA ; vues répliquées ; diffusion et XR |

---

## 10. Questions pour le mainteneur (recommandation en premier)

1. **Texte : un rendu à deux chemins (atlas net pour le corps de texte, courbes exactes pour le
   reste) ?** *Recommandé : oui, décidé par le banc `prep-ui-texte` ;* si le banc montre que les
   courbes seules suffisent, on garde un seul chemin. Autre option : tout en MSDF (plus simple,
   moins net).
2. **Mise en page : Taffy derrière nos types d'abord ?** *Recommandé : oui.* Autre : une mise en page
   écrite par nous dès le départ (plus de travail, gain à prouver).
3. **Vello comme module facultatif ?** *Recommandé : oui, jamais sur le chemin du jeu.* Autre :
   l'écarter, tout tracer nous-mêmes.
4. **Lecteur d'écran intégré pour les consoles ?** *Recommandé : oui, écrit, bloqué visible
   jusqu'aux kits.* Autre : attendre les kits.
5. **Localisation : Fluent d'abord, MF2 plus tard ?** *Recommandé : oui.*
6. **Polices : un jeu minimal livré avec le jeu, le reste en repli système ?** *Recommandé :
   oui.* La licence des polices livrées (les licences de polices ouvertes ne sont pas dans la liste
   de `deny.toml`, qui ne regarde que les crates) est à valider par vous : [non vérifié] pour
   chaque police.
7. **Minimums d'accessibilité (XAG 101 et 102, GAG de base) comme valeurs par défaut ?**
   *Recommandé : oui.* Autre : tout en option.
8. **Un petit mode immédiat de débogage, éteint par défaut ?** *Recommandé : oui* (module).

---

## 11. Ce qui n'est pas vérifié

- **Aucun chiffre du moteur** : aucun banc n'a été lancé ; tous les chiffres sont ceux des
  projets cités, sur leur matériel.
- Brevet Loop-Blinn : date d'expiration lue seulement dans un fil de discussion.
- Brevets sur le sous-pixel hors ClearType, sur l'encodage de glyphes, sur la navigation spatiale,
  sur les cartes de distance : aucune recherche d'antériorité faite ; à faire relire avec
  `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/002-etudes-etude-brevets-rendu.md`.
- Licence de `hb-gpu`, de RmlUi, de Dear ImGui, de Godot, de Clay, de msdfgen : de mémoire.
- Arbre transitif complet des dépendances (seules les dépendances directes ont été relevées).
- État de MF2 dans ICU4X ; maintenance de Fluent depuis mai 2025 ; état de `tts`.
- Support des écritures complexes écriture par écriture ; qualité de HarfRust sur arabe, hindi.
- Tailles de texte minimales en réalité virtuelle (aucune consigne Meta ou OpenXR lue).
- API de synthèse vocale et de zone sûre des kits console (confidentielles).
- Valeurs des réglages système d'accessibilité (échelle de texte, réduction de mouvement) par
  plateforme.
- Interaction de l'interface avec le DLSS, le FSR et le XeSS.
- Réalité des performances de `vello_gpu` face à Skia sur GPU : aucun banc public lu.
- Droit : application exacte de l'EAA aux jeux, à lire dans le texte officiel.
- Quel pourcentage du texte d'un jeu type tient au corps de texte, base du pari de la §2.4.

---

## Sources principales (consultées le 2026-11-18)

Brevet et rendu de courbes : terathon.com « A Decade of Slug » (2026-03-17), hackaday.com
(2026-03-20), PR 5878 de HarfBuzz, Lengyel JCGT 6(2) 2017, gabdube.github.io, Chlumský CGF
2018, doc Godot « Using fonts », freetype.org/patents.html, patents.google.com US7564459B2.
Pile Rust : linebender.org/blog (2026 Q1, décembre 2025), README de Vello, Parley, Masonry,
Taffy, AccessKit, Clay, versions et licences de crates.io. Accessibilité : learn.microsoft.com
(XAG 101, 102, 112), gameaccessibilityguidelines.com, godotengine.org/releases/4.5, docs
Unity 6.x, igda-gasig.org, Machado et al. IEEE TVCG 2009. HDR et VR : doc Unity URP,
developer.nvidia.com, doc Godot OpenXR, forums Meta. Navigation : brouillon W3C, docs Gameface.
