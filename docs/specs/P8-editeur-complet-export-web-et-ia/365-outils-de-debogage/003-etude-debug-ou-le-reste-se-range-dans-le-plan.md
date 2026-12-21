# Étude : le débogage pour les créateurs de jeux — partie 2/2
Index : [etude-debug.md](001-etude-debug.md)

## 5. Où le reste se range dans le plan

| Chantier | Ce qui s'y range |
|----------|------------------|
| **P2** (GPU) | rendu des formes et du texte de débogage (passe légère hors des passes de jeu) ; zones GPU sur Metal ; capture par l'outil du système ; compteurs de latence ; images perdues |
| **P3** (rendu) | vues de culling, de détail, de visibilité ; images de débogage des tampons (couleur, normales, profondeur, identifiants) |
| **P3b** (premier éditeur) | menu « Débogage » depuis le catalogue ; inspecteur sur la réflexion et `link` ; barre de temps ; panneau de profil ; sélection d'objet avec ses formes |
| **P3c** | vues des passes d'image complète (ombres, réflexions) |
| **P4** (assets) | profil de chargement, assets en mémoire, instantanés comparables |
| **P5** (physique) | formes de collision, capsules, contacts, articulations, rayons ; pause et pas à pas (déjà au plan) ; physique lisible dans la barre de temps |
| **P6 / P6b** | cellules chargées ; squelettes, poses, ragdoll, interface, sons ; rembobinage d'animation |
| **P7** (code de jeu) | macros de débogage compilées à vide en production, points d'arrêt, rechargement à chaud, variables ; sorties « test » et « production » (DEC-113) |
| **P8** (éditeur complet) | mode Play branché sur inspecteur et barre de temps ; visionneur du journal visuel ; comparaison de deux enregistrements (client et serveur) |
| **P8b / P8c** | sortie « test » dans un navigateur, à étudier ; une IA locale qui lit formes et vues (outil de développement seulement) |
| **P9 / P9b** | fantômes, corrections, empreintes, mauvaises conditions, profil réseau ; vues de serveur, accès d'exploitation à portées, relevés de parties signalées |
| **P10** | lumière indirecte, ciel, ombres virtuelles |

---

## 6. Les bancs de préparation à écrire avant de choisir

Sur la machine de référence (MacBook Pro M2 Max, Metal) seulement ; les autres plateformes restent conçues sans être mesurées.

1. **`debug-off` / `debug-draw`** : coût d'un appel de dessin éteint, puis allumé, avec le modèle d'anneaux de `core.md` §3.4 ; il tranche les budgets de §3.9. À faire avant de figer le journal et la réflexion.
2. **Photo du monde** : coût et taille d'une photo, d'une restauration, de N pas resimulés, selon la taille du monde ; décide la fréquence par défaut des photos du retour dans le temps.
3. **Observation** : latence et coût d'un abonné `+watch` sur N composants ; vérifie « au plus un message par pas ».
4. **Allumer ne change rien** : rejeu avec toutes les catégories allumées, mêmes empreintes.
5. **Capture GPU par programme sous Metal** : possible ou non, et comment (point `non vérifié`).

---

## 7. Ce qui n'est pas vérifié

- Les chiffres de Tracy (8 à 18 ns, 2,25 ns contesté) viennent de miroirs de son dépôt et de sa FAQ ; matériel non précisé ; licence non lue (la décision de P0 vaut, DEC-061).
- Gizmos et `Debug.DrawLine` d'Unity (404) ; PIX ; `show collision` et `stat` de l'app de référence ; Network Profiler de l'app de référence ; modules du Profiler d'Unity et surcoût ; diagnostics de Bevy ; modèle de temps de Rerun ; contenu des présentations d'Insomniac, de Remedy et d'Overwatch.
- Le coût réel des tampons de dessin en Rust : aucun chiffre trouvé.
- Capture GPU déclenchée par programme sous Metal.
- Savoir si les outils de Godot et d'Unity existent dans un jeu exporté : les pages sont muettes.
- Les noms et numéros de design de la partie 4 ont été relus dans les designs le 2026-11-18 ; une section peut bouger aux amendements.
- Rerun, `puffin`, `bevy_remote` : aucune n'est recommandée comme dépendance ; si l'une l'est un jour, `deny.toml` tranche (DEC-061).

---

## 8. Questions pour le mainteneur

À poser en questionnaire (DEC-088). Ma recommandation est en premier.

1. **Une console dans le jeu livré ?** (touche pour taper une commande dans la fenêtre du jeu, menu de débogage, cheats). **Recommandation : réglable, par un module `console` que le projet choisit (DEC-101) ; présent en sortie « test », absent par défaut en « production », et un jeu qui la veut en production la choisit et la protège par un droit (comme Roblox).** Alternatives : oui toujours (coûte du code et une surface d'attaque en production) ; non jamais (ferme la porte aux jeux qui en font une fonction).
2. **Une crate de plus pour le débogage** (`debug_draw`), comme `t3dd_journal` en DEC-108 : **oui** : c'est ce qui permet de la compiler à vide.
3. **Le visionneur du journal visuel : à nous dans l'éditeur (P8), ou un outil externe ?** **Recommandation : à nous**, cohérent avec « l'interface est un client comme les autres » ; Rerun reste une référence d'étude, pas une dépendance.
4. **Un accès d'exploitation aux serveurs en ligne (P9b) à la manière de Roblox ?** **Recommandation : oui, comme module distinct à portées, décidé en P9b ; rien en P1** que le principe « même fil, transport levé plus tard ».
5. **Des compteurs minimaux (images par seconde, durée du pas, mémoire) en production ?** **Recommandation : oui, réglage éteint par défaut**, une écriture par pas.

---

## 9. Sources

Les pages de documentation ont été consultées le 2026-11-18. Les liens sont ceux de la recherche d'origine.

L'app de référence (base d'étude seulement) :
- Gameplay Debugger : https://dev.epicgames.com/documentation/en-us/unreal-engine/using-the-gameplay-debugger-in-unreal-engine
- Visual Logger : https://dev.epicgames.com/documentation/en-us/unreal-engine/visual-logger-in-unreal-engine
- l'outil d'analyse (Insights) de l'app de référence : https://dev.epicgames.com/documentation/en-us/unreal-engine/unreal-insights-in-unreal-engine
- Le débogueur visuel du moteur physique de l'app de référence : https://dev.epicgames.com/documentation/en-us/unreal-engine/chaos-visual-debugger-in-unreal-engine
- Animation Rewind Debugger (résultat de recherche, page non lue en entier) : https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-rewind-debugger-in-unreal-engine
- Dessin de débogage et builds livrés (forum) : https://forums.unrealengine.com/t/how-can-i-use-drawdebug-functions-in-a-shipping-build/409965

Unity :
- Physics Debugger : https://docs.unity3d.com/es/Manual/PhysicsDebugVisualization.html
- Frame Debugger : https://docs.unity.com/en-us/engine/current/manual/analysis/graphics-performance-profiling/profiling/frame-debugger-window
- Profiler : https://docs.unity.com/en-us/engine/current/manual/analysis/profiler
- Fenêtre Hiérarchie des entités : https://docs.unity3d.com/Packages/com.unity.entities@1.3/manual/editor-hierarchy-window.html

Godot :
- Outils de débogage : https://docs.godotengine.org/en/stable/tutorials/scripting/debug/overview_of_debugging_tools.html
- Profileur : https://docs.godotengine.org/en/stable/tutorials/scripting/debug/the_profiler.html

Bevy :
- Gizmos : https://docs.rs/bevy/latest/bevy/gizmos/index.html
- Protocole distant : https://docs.rs/bevy/latest/bevy/remote/index.html
- `bevy-inspector-egui` (via résultats de recherche) : https://github.com/jakobhellermann/bevy-inspector-egui

Roblox :
- Developer Console : https://create.roblox.com/docs/studio/developer-console
- MicroProfiler : https://create.roblox.com/docs/studio/microprofiler

Autres :
- Tracy : https://github.com/wolfpld/tracy (surcoût via des miroirs de son dépôt et de sa FAQ, secondaire)
- RenderDoc, interface dans l'application : https://renderdoc.org/docs/how/how_capture_frame.html
- Débogueur Metal : https://developer.apple.com/documentation/xcode/metal-debugger
- Superluminal : https://superluminal.eu
- Rerun : https://www.rerun.io/docs/concepts/how-does-rerun-work
- rr : https://arxiv.org/pdf/1705.05937 et https://robert.ocallahan.org/2014/03/introducing-rr.html
- Pernosco : https://pernos.co/about/overview/
- `puffin` : https://docs.rs/crate/puffin/latest ; `tracing` et filtrage à la compilation : https://docs.rs/tracing/latest/tracing/level_filters/index.html
- Désynchronisation et retour en arrière (`ggrs`) : https://docs.rs/crate/ggrs/0.12.0/source/src/sessions/p2p_session.rs
- Insomniac, refonte des outils, 2012 (titre) : https://fr.slideshare.net/cellperformance/rebooting-the-insomniac-tools-pax-dev12
- Rejeu d'Overwatch (titre) : https://gdcvault.com/play/1024053/contactUs

Dépôt : `docs/regles/09-tout-pilotable.md`, « Choix du mainteneur » des specs (DEC-101, 113, 132, 133, 136, 137, 141), `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, `docs/specs/000-suivi/P3b`, `P5`, `P7`, `P8`, `docs/specs/000-etudes/007-pilotage-et-automatisation/etude-reference.md`, `docs/specs/P5-physique/027-physique/001-etude-reference.md`.
