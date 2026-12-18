# interface-de-jeu — 13.5 Ce que ce design demande aux autres designs … 13.10 Ce que la reprise d'accord avec `presentation.md` a changé (2026-11-30) (partie 3/3)
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

### 13.6 Ce qu'il faudrait verser à la spec `interface-en-jeu.md`

Le source de l'app de référence n'a pas été relu pour ce design : chaque point ci-dessous a été conçu sur l'état
de l'art, et la spec devrait le lire pour confirmer qu'on fait mieux (sa §15 les liste comme non lus).
À confier à un lecteur de spec :

1. **La saisie de texte et la méthode de saisie** : comment la composition arrive aux champs, sur quel
   fil, avec quel coût, et ce qui bloque l'image.
2. **Le presse-papiers et le curseur** : appels synchrones ou non ; formes de curseur ; curseur logiciel
   ou du système.
3. **Le mode d'entrée** (interface seule, jeu, mixte), la capture et le verrou de la souris, le focus
   clavier, la molette : leur règle et leur coût par image.
4. **Les menus et fenêtres surgissantes** : **lus pour l'éditeur** le 2026-11-30 (`editeur.md` §17.4,
   §17.5) ; reste, pour `interface-en-jeu.md`, ce que fait l'interface d'un jeu (couche de la fenêtre,
   jeu en plein écran, réalité virtuelle) et ce que cela coûte par image.
5. **Le glisser-déposer** : **lu pour l'éditeur** (`editeur.md` §17.6) ; reste le glisser dans
   l'interface d'un jeu.
6. **Les arbres et tableaux** : vues en liste, recyclage, hauteurs variables, coût d'une régénération
   (CL-15 le décrit en surface).
7. **Les styles et thèmes** : comment une couleur arrive au dessin, et ce qu'un changement de thème
   refait.
8. **Le texte bidirectionnel et les écritures complexes** : la mise en forme, le cache, la coupe des
   lignes.
9. **L'accessibilité** : ce qui est exposé aux lecteurs d'écran, quand l'arbre se construit, ce qu'il
   coûte sans client.
10. Les **manques annoncés** de sa §15 : vocabulaire des contraintes de mise en page ; primitives
    visuelles (coins, ombres, dégradés, anticrénelage, HDR) ; animations d'interface ; interface dans
    le monde et ses entrées.
11. Les `[à vérifier]` de sa §15 qui pèsent sur la comparaison du banc `bench/cmp-interface` : l'état
    par défaut de l'invalidation globale dans les modèles de projet, et le réglage au mieux à poser dans
    la fiche du banc.

### 13.7 Ce qui n'a pas pu être vérifié

- **Le routage (DEC-279), reprise sur la conformité DEC-279** : que la frontière tire le déplacement
  d'un pas des sommes et non des enregistrements (`presentation.md` §3.10 ; sinon le mouvement déjà
  sommé sous capture compte comme une arrivée, et le gain « aucun lot pendant une partie à la souris
  capturée » tombe, sans rien d'autre) ; qu'un seul lot d'image soit en vol à la fois par étage de
  sortie et qu'un seul étage porte l'étape d'interface (`frame.md` §3.6, §3.17 ; sinon le texte dit
  déjà ce que fait le conducteur) ; que les touches, les boutons, le mouvement relatif et la molette
  d'une souris et d'un clavier viennent bien du même fil sur chaque plateforme de bureau, comme la table
  de `presentation.md` §3.9 l'écrit (sous macOS, les rappels de GameController et les événements de
  winit sur le fil principal) : **une règle imposée au lot `entrees-L4`** (les gestionnaires du clavier
  et de la souris de GameController sur la même file), qui la vérifie ; si elle ne tient pas, le reste
  (1) du §3.7 vaut aussi pour le clavier réel, à sa taille, compté de même (n2) ; le délai de lecture
  de gilrs sous Linux (lot `entrees-L3`) ; le temps s que met l'étape à publier sa main et g sa
  géométrie, le coût du saut de lot au-delà du réveil du conducteur, celui du passage, et la durée de la
  caméra arrêtée derrière un raccourci qui garde finalement la capture : rien n'est mesuré ; la place
  de l'étape d'une racine `offscreen` d'un hôte sans fenêtre dans les lots de `frame.md`, que le lot
  d'étape sans image suppose (demande 30 (d)) : à relire avec `frame.md` au lot qui la porte.
- Les chaînes complètes de dépendances d'`accesskit_winit` (sous Linux surtout), d'`arboard`, de
  `fluent-bundle` : non résolues, rien n'est téléchargé ; `cargo deny` au départ des lots.
- La dernière version de `fluent-bundle` ; la licence de `wl-clipboard-rs` et de `x11rb`.
- Les fils propres d'`arboard` sous X11 et d'`accesskit_unix`.
- Le dépôt de fichiers sous Wayland dans winit 0.30 ; les positions pendant un survol de fichier venu du
  système.
- Les propriétés d'accessibilité de l'éditeur de texte de Parley 0.13 (l'étude dit que Parley a ajouté
  les propriétés de texte d'AccessKit en 2026 ; la page de l'éditeur lue ne les montre pas).
- L'absence d'`unsafe` dans le chemin de Taffy employé.
- La valeur de « vitesse du zoom à la molette » de l'éditeur web (charte règle 10), et l'éditeur web
  lui-même, pas relu pour ce design (T3D-11 : sa mise à jour est la première étape du chantier).
- Le brevet Loop-Blinn (non employé) ; aucune recherche d'antériorité sur la navigation spatiale, la
  découpe arrondie dans le shader, les tuiles (étude §11).
- Tout ce que la couche du système doit vérifier pour DEC-275 : la liste est celle de `presentation.md`
  14.14 ; ce design ne le tranche pas.
- Si `arboard` 3.7.0 sait écrire un format propre à une application (défaut retenu de la question 16 ;
  `presentation.md` 14.14 le dit aussi).
- (Levé à la passe courte, m4 : `presentation.md` 14.1 déclare `CloseCause::Reclaimed`, la cause de
  reprise d'une fenêtre de la réserve, dans `RaisedClosed`.)
- Le défaut `ui.alert.arm_delay_ms` (1 000 ms) : choisi par raisonnement, non mesuré ni comparé ;
  à juger par le mainteneur.
- La barre de titre que winit 0.30.13 dessine sous GNOME et Wayland ; qu'une version de Windows 11 de
  2026 assombrisse d'elle-même la barre de menus de Win32 ; le menu du système d'iPadOS.
- La correction de la vision des couleurs sur les teintes de la charte (à juger à l'écran). Le numéro
  de la ligne directrice de Microsoft sur le mouvement est vérifié : XAG 117, « Visual distractions and
  motion settings » (Microsoft Learn, consultée le 2026-11-30).
- Le poids des polices Noto par écriture (question 9), donné en ordre de grandeur.

### 13.8 Ce que la conformité du 2026-11-30 a trouvé (seconde passe, 2026-11-30)

La relecture de conformité du premier brouillon (1 bloquant, 18 majeurs, 21 mineurs) a été vérifiée
point par point sur le texte, sur les designs cités (lus sur `develop`) et sur le code de l'aperçu.
Tous les constats sont justes ; aucun n'est écarté. Ce qui a changé, et où :

| Constat | Correction | Où |
|---------|------------|----|
| B1 actions sans commande | `ui.root.open`, `ui.root.close` (cible hors écran), `ui.root.set` et `ui.root.reset` (zone sûre, échelle, direction, langue…), `ui.animation.list`, `.play`, `.stop` (et les animations déclarées en données), `ui.hit.get` ; plus `ui.file_dialog.open` et `ui.image.*` ; essai `ui_actions_have_commands` | §9, §3.10, §4 |
| M3 la demande 1 change `presentation.md` | (remplacé par DEC-279) la porte **décide avant l'écriture**, le producteur écrit lui-même ; rien n'est réécrit ; file d'injection et anneau de texte de l'interface ; un relâché suit son appui ; ce que garde le rejeu ; table des garanties tenues ; la course bornée et comptée, déclarée | §3.7, §5, §13.1, §13.5 (demande 1), §11 |
| M4 les clics et glissés passaient au jeu | sommes et boutons tenus **du jeu** dans `InputStateBoard`, lus par le jeu ; essais `ui_drag_does_not_move_game_camera`, `hud_press_is_not_a_game_press` | §3.7, demande 1 |
| M5 les mouvements sur un même élément | `Interaction.moves` (`none`, `over`, `captured`), `input_owner` d'une vue 3D (`ui` ou `game`) | §3.2, §3.7, §4 |
| M1 « une seule écriture » mal imposée | liste fermée des rôles en un fichier ; `Leaf` permis dans deux crates seulement ; `game.*` refusé au moteur ; primitives sans intention ; composé sans pointeur brut ; `ui_debug` interdit à l'éditeur ; traits de surface en données ; un essai par voie ; résumé ramené à ce que le code impose | §3.5, §4, résumé |
| M2 dépendances vers le haut | les contrats sont déclarés en couche 2 (`InputGate` dans `t3dd_input`, remplacé par DEC-279 par `InputRouter`, `FinalComposeList` dans `t3dd_present`, `NativeMenuRows` et `FileDialogRequest` dans `t3dd_platform`) | §3.21 (neuf), §3.1, §4, demandes 1, 5, 8, 23, 24 |
| M6 partage entre fils | instantané par cellule sous numéro de séquence ; cache de formes écrit par la seule sous-étape 5, lu par emprunt partagé ; tampons de tracé déplacés ; peinture par tranches disjointes | §3.22 (neuf), §5, §6 |
| M7 les listes et leurs changements | `RowChange`, remis par le composant quand son alimentation émet | §3.15.1, §4 |
| M9 boîtes de fichiers | boîtes du système par un pont de `presentation.md` (demande 24), commande `ui.file_dialog.open`, choix dans le projet resté dessiné ; G2 et G3 corrigés | §3.15, §3.15.7 (neuf), §3.19, §10, §11 |
| M8 échelle et accessibilité | règle d'échelle d'une racine selon sa taille, avec arrondi pour la netteté ; `ui_access.*` déclarés avec défauts et bornes ; vision des couleurs appliquée à la palette | §3.2, §3.17, §9 |
| M10 table de l'aperçu | refaite sur `apercu/premiere-fenetre` à `ef428199` (qui contient `apercu/texte` à `dfc3c7a9`) : `sysmenu.rs`, `labels.rs`, `shell.rs`, `ui.rs`, `drop.rs`, `pointer.rs`, la fenêtre de réglages et tous les composants ; `muda` repris de l'aperçu | §3.16, §10 |
| M11 le chiffre de 13 ms | dit relevé du journal, pas un banc ; « la cause » devenue une hypothèse | §1, §3.16, résumé |
| M12 écarts non déclarés | lecture de la spec non faite, `vello_cpu`, fichiers partagés entre lots (et la course, la possession par fenêtre, le budget de mise en page, les gestes, le presse-papiers) | §13.1 |
| M13 techniques | T-EDI-1 à 5, 7, 8, 11, 15, 18, 19, T-RND-21, T-RND-29, T-PHY-16, T-EFX-23 ; T-UI-6 en écart | §8 |
| M14 images en P4 | `ImageRef`, `UiImages`, le raccord par `ImageRef::Asset` | §3.10, §4 |
| M15 lots qui se chevauchent | table fixe des sous-étapes et points d'accroche dans `stage.rs`, remplis par chaque lot depuis ses fichiers ; exception d'une ligne déclarée ; `ui-ecrans-moteur` sans dépendance de code | §14, §13.1 |
| M16 questions | douze questions, rangées, en mots simples, une phrase sur ce que chacune change ; téléchargements, barre de Windows, lecture de la spec ajoutées ; « votre consigne » ramené à la lecture de DEC-272 ; option interdite par DEC-265 retirée ; question de GNOME refaite sans la prémisse de GTK | §13.4, résumé |
| M17 Xbox | une colonne par plateforme | §3.19 |
| M18 gestes venus du moteur étudié | signalés à la porte (question 6) | §3.16, §13.1 |
| Mineurs 1 à 21 | noms de réglages accordés ; valeurs de la charte déclarées (écarts, icônes, barres sur la vue, courbe) ; `ui.capture` en `persist` avec un fichier ; noms de capacité de `presentation.md` ; le geste de `commandes.md` cité ; T3D-6 et DEC-081 signalés ; mise en page hors budget (demande 25 à `frame.md`) ; retour de la couche vivante sans image ; survol sans effet sans image ; première ouverture comptée ; `gate_allocates_nothing` (remplacé par DEC-279 : `routing_allocates_nothing`) ; INV-5 et INV-10 ; noms de styles de texte à nous ; rangée d'édition du menu selon le focus ; Fluent dû en P3b ; poids des polices chiffré ; résumé ; GNOME sous Wayland ; chemin `copy` ; seuil de C-11 ; source des exigences | passim |

**Complément du même jour** (demandé par l'architecte de `commandes.md`) : la colonne
« Destructrice ? » du §9 est accordée à `commandes.md` amendement [`042-les-arrets-de-l-auteur-de-commandes-l3`](../../P1-coeur-du-moteur/007-commandes-et-pilotage/amendements/042-les-arrets-de-l-auteur-de-commandes-l3.md) (points 60, 62, 67, 69) et à
DEC-270 et DEC-274 ; fermer un écran ou une racine garde ses brouillons (DEC-270 : garder coûte peu) ;
la marque « ne peut pas être annulée » se montre avant d'agir, sur le contrôle (§3.5).

### 13.9 Ce que la troisième passe a changé (2026-11-30)

Après la seconde conformité (2 bloquants, 6 majeurs, 13 mineurs ;
`.claude/worktrees/comptes-rendus/conformite/interface-de-jeu-conformite-2-2026-11-30.md`), après DEC-275
et la spec éditeur §17. Aucun constat écarté ; aucune promesse retirée sans question (le glisser simulé
entre fenêtres reste le repli ; la seule perte, la touche de la course, est la question 13).

| Constat | Correction | Où |
|---------|------------|----|
| N1 une IA peut approuver à la place d'une personne | l'origine d'une entrée (`Person` ou `Session`), posée par le producteur ; une commande jouée par l'interface garde la session et les droits de l'origine ; l'accord d'une perte de travail n'accepte que `Person` (alerte du système, élément `person_only`) ; la réponse d'une boîte de fichiers garde l'auteur de qui l'a ouverte ; table par chemin ; demande 19 complétée | §3.7, §3.5, §3.15.5, §3.15.7, §3.17, §9, §13.5 |
| N2 DEC-275 | chaque objet classé dans une ligne de DEC-275 ; une forme unique de ce qui s'ouvre (`RaisedSpec`, `RaisedAsk`), deux hôtes (`system` pour l'éditeur, `layer` pour un jeu), une règle par racine ; la réserve de fenêtres ; plus de voile ni de pile dessinée dans l'éditeur ; l'en-tête à nous sur chaque fenêtre, ses zones servies au système ; le glisser-déposer du système ; demandes 26 et 27 à `presentation.md` ; spec éditeur §17 reprise (EX-15 à EX-26, Q-16 à Q-25, EDT-F18 à F32) | résumé, §1, §2, §3.2, §3.15.4 à §3.15.7, §3.16, §3.19, §3.21, §4, §5, §6, §7, §8, §9, §10, §11, §12, §13, §14 |
| N3 la septième voie de « une seule écriture » | `tools/ui-leaf-crates.txt` à trois colonnes, ne change que par un amendement validé, écrit par l'agent qui conduit ; genre `game.*` refusé dans un panneau de l'éditeur ; raccourcis locaux refusés sur un genre primitif ; trois essais | §3.5, §14 |
| N4 la touche perdue | écrite comme le retrait d'une promesse de `presentation.md` ; question 13 ; la perte écrite dans la demande 1 ; scénario de banc | §3.7, §13.1, §13.4, §13.5, §12 |
| N5 les lots du côté producteur | lots de `presentation.md` proposés et nommés dans les demandes (`entrees-porte`, `fenetre-accessibilite`, `fenetre-menu-natif`, `fenetre-boites-fichiers`, `fenetre-surfaces`, `fenetre-alertes-notifications`, `fenetre-glisser-systeme`, `fenetre-en-tete`) ; nos lots en dépendent ; `ui-surcouches` coupé en `ui-surfaces` et `ui-surfaces-systeme`, `ui-en-tete` neuf | §13.5, §14 |
| N6 un fait non établi sur DEC-272 | « lecture de l'agent qui conduit (DEC-272), à confirmer » partout | résumé, §1, §3.15.6 |
| N7 la question 3 | recommandation : garder la barre claire ; l'exception à la règle sur le code non vérifié et le vrai risque dits | §13.4 |
| N8 le fil et la licence des boîtes de fichiers | la chaîne exacte de `rfd` 0.18.0 (aucune crate D-Bus, `libdbus-1` du système chargée au lancement, précédent de `libudev`) ; le fil de Windows inscrit | §3.15.7, §10, §13.1, demande 24 |
| mineurs 1 à 3 | ordres de mémoire de Boehm écrits ; numéro de génération de la grille ; numéro du bloc des prises ; essai sur ARM | §3.22 |
| mineur 4 | arbre équilibré de blocs de hauteurs (O(k + log n) à l'insertion) | §3.15.1, réglage `ui.rows.block` |
| mineur 5 | boutons tenus de l'interface ; un relâché après `Both` va aux deux | §3.7, demande 1 |
| mineur 6 | `t3dd_present` dans les dépendances de `t3dd_ui` | §3.1 |
| mineur 7 | la possession par fenêtre : précédent de `WindowKeepAlive` cité, aucune question | §13.1 |
| mineur 8 | le remplacement de `vello_cpu` dit dans le résumé | résumé |
| mineur 9 | renvoi à la question 5 | §1, §3.5 |
| mineurs 10 et 11 | « L'app de référence » nommé ; « par épaisseur de lettre (normale, grasse) » | §13.4, §3.16, §13.1 |
| mineur 12 | `ui.metric.*.title_bar` gardé : hauteur de notre en-tête sur toutes les fenêtres | §3.15.6, §9 |
| mineur 13 | le mot de position du pointeur : `InputStateBoard::pointer_at`, dans `t3dd_input`, un écrivain (le fil principal) (remplacé par DEC-279 : le passage lit la position dans l'ordre de la fusion) | §3.7, §3.21, demande 1 |
| §3 du rapport : la barrière du cache de formes | dite : une barrière commune à toutes les racines entre les sous-étapes 5 et 6 | §3.22 |
| §5 du rapport : les questions | toutes relues ; 3, 6, 9, 10, 11, 12 réécrites ; 13 à 18 ajoutées ; ce qui relève de la couche du système renvoyé à `presentation.md` | §13.4, résumé |

### 13.10 Ce que la reprise d'accord avec `presentation.md` a changé (2026-11-30)

Après la troisième conformité (1 bloquant, 8 majeurs, 14 mineurs ;
`.claude/worktrees/comptes-rendus/conformite/interface-de-jeu-conformite-3-2026-11-30.md`) et
`presentation.md` amendement [`014-les-surfaces-du-systeme-dec-275`](../../P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/amendements/014-les-surfaces-du-systeme-dec-275.md) (commit `cc467214`, point 14.16 : un seul propriétaire par chose ; ses
dix points pour l'interface appliqués tels quels). Aucune promesse retirée sans être dite : ce qui
passe à `presentation.md` y est tenu.

| Constat ou point | Correction | Où |
|------------------|------------|----|
| B1 deux chemins vers les droits d'une personne | l'action d'un avis joue sous la session qui l'a posé ; toute réponse écrite par une commande porte `Session` ; aucune commande ne répond une alerte ; chaque chemin rejoué ; essais `notice_action_keeps_poster_session`, `command_written_answer_is_session` | §3.7 (trois règles, table), §3.15.5, §4, §9, demande 1 |
| accord (1) les noms | types de `presentation.md` 14.1, déclarés dans `t3dd_platform` ; l'interface n'en déclare aucun | §3.21, §4 |
| accord (2) les commandes | `ui.alert.answer`, `ui.alert.list`, `ui.file_dialog.open` retirées ; `ui.raised.*`, `ui.menu.open`, `ui.notice.*` appellent `system_ui.*` | §9, §3.15.5, §3.15.7 |
| accord (3) les réglages | `ui.raised.pool`, `.pool_keep_ms` retirés ; `ui.raised.max_work_share_permille` à 1 000 ‰ avec la raison de `presentation.md` (le chiffre de l'app de référence retiré) ; `ui.tooltip.host` seul réglage des bulles ; `ui.alert.arm_delay_ms` neuf (1 000 ms) | §9 « Réglages » |
| accord (4) l'en-tête | la carte `WindowPartMap` publiée par l'interface ; `WindowPartSource` et `part_at` retirés ; `SystemMenu` ; `window.button` selon la question 12 de `presentation.md` | §3.15.6, §3.21, §3.22, §5, demande 27, lot `ui-en-tete` |
| accord (5) la réserve et le placement | la réserve de `presentation.md` ; `place_floating` remplacé par `place_raised` | §3.15.5, §4, §6 |
| accord (6) les replis | ouverts par l'interface sur `absent` ; réponse de son dialogue d'origine `Person` sur la même demande ; défaut jamais destructeur ; armement | §3.15.5 |
| accord (7) les affirmations corrigées | Wayland (question 16 de `presentation.md`), la fenêtre clé de macOS, `show_window_menu` sous X11, `ashpd` sans `libdbus-1`, le fil `t3dd-os-dialog` | §3.15.4 à §3.15.7, §3.19, §8, §10, §13.1 |
| accord (8) les lots | ceux de `presentation.md` 14.12 ; `ui-surfaces-systeme` réduit à la part de l'interface | §14 |
| accord (9) les dépendances | la liste unique de `presentation.md` 14.11 ; les cinq qui y manquent demandées (demande 28) | §10, §13.5 |
| accord (10) les questions | 2 fondue dans la 17, 3 et 10 dans la 13 de `presentation.md` ; 14 posée une seule fois, ici | §13.4 |
| M2 le bouton par défaut | « Annuler » par défaut et focalisé ; armement ; `enter_never_approves_loses_work` | §3.7, §3.15.5 |
| M3 zéro allocation sur l'hôte `system` | la racine vit avec sa fenêtre ; rangées dans une réserve ; instantané borné ; « autre taille » dit ; essai rejoué | §3.15.5, §6, §9 |
| M4 la fenêtre clé | la règle de la chaîne dans `CloseRules` ; `click_in_list_keeps_it_open` | §3.15.5, §4, §11 |
| M5 le glisser du système | « Wayland compris » retiré ; la cible par `presentation.md` 14.16 ; le coût de la question 11 corrigé | §3.15.4, §3.19, §13.4 |
| M6 `libdbus-1` | `ashpd` ; `rfd` retiré sous Linux, et ses fils | §3.15.7, §10, §13.1 |
| M7 la demande 23 | « aucune barre de menus » seulement ; les boutons renvoyés à la demande 27 et à la question 12 | §13.5 |
| M8 un seul questionnaire | six questions posées (4, 5, 12, 13, 14, 15) ; 2, 3, 10 fondues ; 1, 6, 7, 8, 11, 16, 17, 18 en défaut retenu ; 9 plus tard ; table en tête | résumé, §13.4 |
| mineurs 1 à 14 | Fenwick du lot `ui-rangees` ; essai de la bulle déplacé à `ui-surfaces` ; `ui-debogage` dépend de `ui-surfaces-systeme` ; liste de DEC-269 ; `show_window_menu` sous X11 ; fils de `rfd` sous Linux (tombés avec M6) ; barres posées sur la vue 3D classées ; le résumé dit la limite de l'accessibilité du système ; le rejeu sous la session qui le lance ; le partage du clavier dans le champ qui propose (`Shares`) ; `ui.raised.pool` retiré ; question 2 et ce que tirent les bibliothèques ; mots des questions 1, 9, 11, 13 ; les services de texte du système ; l'hôte `system` refusé dans un jeu sans `system_ui` | passim |
| **Passe courte du 2026-11-30**, après la conformité ciblée des deux designs (`interface-et-presentation-14-conformite-ciblee-2026-11-30.md`), faite dans les deux fichiers pour qu'ils restent accordés | **MA** : la carte de l'en-tête n'alloue plus à chaque publication (l'écrivain `WindowPartWriter` recycle `system_ui.header.map_slots` cartes ; publication différée et comptée si toutes sont lues ; `ui_stage_allocates_nothing` joué pendant un redimensionnement) ; **MP1** : accord sur la demande 1 (texte versé et lot complété par `presentation.md`, `fenetre-L1` ajouté) ; **MP2 / m6** : le glisser-déposer de la question 11 devient « sous condition » (winit 0.31 en Rust sûr s'il est publié au départ du lot, sinon FW16 et FA10 décidées alors avec leur dossier) ; **m1** : ce qui protège d'un clic en route sur la feuille de macOS, et la limite ; **m2** : la réponse du dialogue de repli par `FallbackAnswerPort::answer`, origine recopiée de l'événement, identifiant de la demande, essai `fallback_answer_copies_event_origin` ; **m3** : l'avis de fin d'une tâche lancée par une session joue sous elle ; **m4** : `CloseCause::Reclaimed` écrit, la demande et le « non vérifié » retirés ; **m5** : la question 14, option 2, dit son coût en code non vérifié, la bulle de Windows (un titre et quelques lignes) et renvoie Linux à la question 19 de `presentation.md` ; **m7** : mots des questions 5, 12, 13, 15 ; une alerte `person_only` jamais par `zenity` (m-P1 de la couche) | §3.7, §3.15.4, §3.15.5, §3.22, §4, §13.4, §13.5, §13.7, §14, résumé |
| **Seconde conformité ciblée** (`interface-et-presentation-14-conformite-ciblee-2-2026-11-30.md`) et `editeur.md` §18 corrigée | **B1** : la porte suit elle-même les changements de cible déclarés, entrée par entrée (tables de prises et de transitions, mot de transition, réglages `ui.hit.prise_slots` et `ui.hit.transitions_max`, sept essais) ; l'exception à EX-14 réduite au changement de cible imprévisible, moins bien que l'app de référence dans un seul cas, tranché par le mainteneur (élargi aux deux sens par la seconde lecture, puis remplacé par DEC-279 : plus d'exception à EX-14) ; **M1** textes périmés ; **M2** comptes dans `ui.stats`, essais, seuil ; **M4** le sélecteur de couleur comme l'app de référence (fenêtre à notre en-tête, non modale, valeur et pas d'annulation à chaque fermeture, EDT-F38 évité) ; **M5** sélection, Échap, validation au clic dehors, icônes directionnelles, nœud accessible par rôle, pointeur commun à la vue, dans le corps ; **M6** F17, F18, F27, F36, F45, EX-19 (verrouillage et capture à concevoir au lot), EX-31 ; **M7** réglages de bulle sans effet dits, `[tooltip]` bloquée ; **M8** demande 29 à `editeur.md` ; m2, m3, m4, m7, m8, m9, m11, m12 ; EDT-F36 à F40, Q-32, Q-33, §18.9 | §3.5, §3.7, §3.8, §3.15.1, §3.15.3, §3.15.5, §9, §12, §13.1, §13.3, §13.4, §13.5, §13.11, §14, résumé |
| **Seconde lecture de la seconde conformité ciblée** (même rapport, section « Seconde lecture ») | (tout ce qui suit sur la voie « tout de suite » est retiré par la ligne DEC-279, ci-dessous) **S1** : le reste dit dans ses deux sens (perdue, ou donnée à l'application), moins bien que l'app de référence dans les deux ; réduit par la republication des prises à la fin de la sous-étape 3 ; le sens « application » compté par les traces de la porte (`ui.input_misrouted_to_app`, `ui.hit.app_trace_slots`) ; les deux voies et leur prix écrits pour le mainteneur ; **S2** : chaque portée publie ses transitions ; **S3** : la couverture par le numéro d'ordre, la place des champs du mot de transition, l'ordre des deux fils imposé dans l'essai ; **S4** : §3.22 (tables, prise d'arrivée dans la grille, mot à plusieurs écrivains, traces), le numéro de prise dans l'enregistrement (demande 1) ; **S5** : chaque essai dans la ligne de son lot ; EX-19 (la ligne du rapport) ; n1 à n7 ; « l'application » pour ce que l'on fabrique, dans les sections touchées | résumé, §3.7, §3.15.5, §3.22, §5, §9, §12, §13.1, §13.3, §13.4, §13.5, §13.11, §14 |
| **DEC-279, la réponse du mainteneur (« comme l'app de référence »), et la lecture finale** (`interface-et-presentation-14-conformite-ciblee-3-2026-11-30.md`) | la voie (b) : chaque entrée livrée une par une, dans l'ordre, à ce qui a la main à cet instant, décidé par l'interface ; le passage de routage dans un lot court avant chaque pas et chaque image (demande 30 à `frame.md`) ; l'attente derrière une entrée dont l'effet ne se connaît qu'à l'étape ; les demandes de main publiées une fois par étape ; la capture du pointeur par l'application et les sommes capturées (C-7 tenu) ; EX-14 tenue sans exception ; l'exception à EX-11 dite à sa vraie taille ; la mécanique de la voie (a) retirée (prises et transitions publiées pour les producteurs, mot de transition, traces, republication en fin de sous-étape 3, `ui.hit.prise_slots`, `ui.hit.transitions_max`, `ui.hit.app_trace_slots`, les comptes `input_misrouted`, `input_misrouted_to_app`, `prise_overflow`, `transition_contended`, `trace_overrun`) ; M1, M2, M3 tombés avec elle ; M4 (demande 31 à `commandes.md`, `ui.root.open`) ; n1, n2, n5 (les réglages de l'anneau routé), n9 versés ; n3, n4, n6, n7, n8 sans objet | résumé, §3.7, §3.22, §5, §6, §7, §9, §11, §12, §13.1, §13.3, §13.4, §13.5, §13.11, §14 |
| **Conformité DEC-279** (`interface-et-presentation-14-conformite-dec-279-2026-11-30.md` : 3 bloquants, 8 majeurs, 10 mineurs), reprise par un second architecte | **B1** : la borne de l'image (`image_started`, `hand_published`), aucun passage ne route pendant que l'étape peut changer la main ce qui est arrivé après le début de son image ; **B2** : l'anneau routé plein versé dans les sommes, jamais d'arrêt ; **B3** : « reste à router », relance à chaque publication, toute entrée qui fait attendre demande une image, la question de choix par la boîte et sa réponse par une place gardée, `routed_until` pour les minuteries ; **M1** : l'entrée qui active, déclarée par rôle (`changes_hand`, `activates_on`, `may_refuse_close`, `hand_neutral`), dix familles ; **M2** : le prix à la formule (de s à T + s + w, environ une image et demie au pire), la caméra suspendue, l'image retardée de w, le repos ; **M3** : la capture retirée à l'arrivée de la touche par son producteur, ou par l'étape à l'instant, la molette, le reste des deux fils à sa taille ; la seconde chose à trancher retirée ; **M4** : la caméra au curseur libre par relevés prouvés, demande 32 à `presentation.md` ; **M5** : écrivains des sommes, « un mouvement marqué va toujours à l'application » ; **M6** : les promesses de `frame.md` et `commandes.md` dites et mises dans la liste du mainteneur, la variante retirée ; **M7** : `entrees-porte` avant le lot de `frame.md` ; **M8** : `input.routed_full`, `route.read_retries_out` ; m1 à m10 ; et, pour réduire le prix sans rouvrir de reste : la main publiée au départ de l'étape ou après sa sous-étape 3, les entrées qui ne comptent pas et la zone calme | résumé, §3.7, §3.21, §3.22, §4, §5, §6, §7, §9, §11, §12, §13.1, §13.3, §13.5, §13.11, §14 |
| **Seconde lecture de la conformité DEC-279** (même rapport, section « Seconde lecture » : 0 bloquant, 6 majeurs, 8 mineurs), reprise par un troisième architecte | **S1** : un passage ne route rien du tout tant que la main de l'étape lancée n'est pas publiée, aucun lot de routage entre la borne et le lancement, rejoué ; **S2** : la boîte lue jusqu'à la marque du départ (`inbox_mark`), un passage arrêté ne reprend que sur la publication qui répond à son arrêt (`route.relaunch_before_answer`), rejoué ; **S3** : les deux restes à leur taille (la manette en repli sous Windows, environ 8 ms ; la table pleine, fermée du côté sûr), la source juste (spec `presentation-et-latence.md` §4.1), l'injection sans équivalent ; **S4** : la marque `keeps_capture`, contrôlée à l'enregistrement, seuls les raccourcis qui peuvent retirer la capture la suspendent, le reste dit moins bien que l'app de référence (`route.capture_suspended_then_kept`) ; **S5** : g et le clic qui attend la mise en page au prix (vii), l'interface immobile dans la demande 32, l'interface qui bouge dite, le pointeur capturé ou pris qui n'attend pas ; **S6** : le lot d'étape sans image (demande 30 (d), `route.stage_only_lots`), la pause, l'arrêt du moteur, le retrait du module ; **n1** à **n8** : la relecture fausse au plus une image, la règle imposée à `entrees-L4`, le `[à vérifier]` dans le texte du mainteneur, la liste de 14.18, le résumé, la phase `ui_stage`, l'historique marqué, la source juste ; la table des cas tenue à jour | résumé, §3.7, §3.22, §4, §5, §9, §11, §12, §13.1, §13.5, §13.7, §13.11, ce tableau |
| **Troisième lecture de la conformité DEC-279** (même rapport, section « Troisième lecture » : 0 bloquant, 6 majeurs, 13 mineurs), reprise par un quatrième architecte | **T1** : un réveil de l'étape reçu pendant un lot de routage est retenu et lance un lot à sa fin, sans condition d'arrivée ; jamais de relance sur le seul « reste à router » ; rejoué ; **T2** : l'état de l'étape est une seule entrée possédée, le lot d'étape sans image ne part jamais pendant un lot qui porte l'étape, la borne posée en la tenant (ce qui retire la règle à part des « deux images en vol ») ; rejoué ; **T3** : `hand_neutral` accepté seulement sur la liste des commandes neutres que tient le module `ui`, refus `ui.shortcut_neutral_mark_refused` ; le seul reste, un module dont le code ment, dit ; **T4** : le routeur retiré à l'arrêt du module `ui`, quelle qu'en soit la cause, et où vont les entrées ; **T5** : la manette, une image en pause, le programme et son heure passée, partout ; **T6** : la souris soumise au mainteneur, (a) recommandée, (b) dite avec son prix et ce qu'elle change ; **t1** : chaque essai neuf a sa faute ; **t2** : « ne peut lancer aucune image », et ce que l'étape sans image a sali se peint après ; **t3** : un seul nœud pose les mots de l'étape après toutes les racines ; **t4** : la file commune, demande acceptée en `presentation.md` 14.16 (5) ; **t5** : `ui.root.close` marque, l'étape ferme après la lecture de la boîte ; **t6** : la table des accords tient chaque accord possible (2 Kio), le réglage `ui.route.capture_break_chords`, le compte `route.capture_break_overflow` et leur essai retirés ; **t7** à **t9** : les listes du mainteneur complètes ; **t10** : s + w à T + s + w ; **t11** : une seule liste des restes ; **t12** : le protocole de la relance dans la demande 1 ; **t13** : la réserve de la file commune dans le résumé | résumé, §3.7, §3.22, §4, §6, §9, §13.1, §13.5 (demandes 1, 30, 31), §13.11, §14, ce tableau |
| **Quatrième lecture de la conformité DEC-279** (même rapport, section « Quatrième lecture » : propre, 0 majeur, 5 mineurs), reprise par l'architecte, brouillon | **q1** : le clic qui attend la mise en page n'est plus dit moins bien que l'app de référence (il le lit à l'image suivante, sur la même grille ; ici il part plus tôt) ; **q2** : la voie écartée s'appelle « tout de suite », (a) et (b) ne nomment plus que la question de la souris ; **q3** : le résumé dit le coût de la voie (b), le travail de l'interface sans image (`frame.md`) et `ui_stage` (`commandes.md`) ; **q4** : au retrait du routeur, ce que la boîte tenait est compté (`input.router_removed_dropped`, `InputRouter::left_in_box`) et chaque lecture par différence repart des sommes d'origine du moment (essais `router_removed_counts_what_the_box_held`, `router_removed_camera_does_not_jump`) ; **q5** : les modificateurs tenus connus du producteur, `[à vérifier au lot entrees-L4]`, et le repli d'un accord sans bit (`route.capture_break_fallback`, essai `pad_chord_suspends_on_the_safe_side`) ; aucune promesse retirée | résumé, §3.7, §9 (`ui.stats`), §13.5 (demande 1), §13.11, ce tableau |
| **Cinquième lecture de la conformité DEC-279** (même rapport, section « Cinquième lecture » : 2 majeurs, 3 mineurs), reprise par l'architecte, brouillon | **M1** : le repli « modificateurs inconnus » dit à sa vraie taille (une touche seule d'un raccourci qui rend la souris arrête la caméra à chaque appui, compté) dans le résumé, au §3.7, dans la table des cas et au §13.11 (1) ; **M2** : `router_removed_counts_what_the_box_held` et `router_removed_camera_does_not_jump` dans la liste des essais de la demande 1, `pad_chord_suspends_on_the_safe_side` à la ligne du lot `ui-entrees` ; **m1** : les points du prix au §13.11 (1) en tirets, (a) et (b) ne nomment plus que la souris ; **m2** : au retrait du routeur, chaque lecture par différence retire de son départ ce que les sommes de l'application et les sommes capturées ont reçu depuis sa dernière lecture ; **m3** : « chaque accord d'une touche et de modificateurs », « le seul cas où un accord hors de la table arrête la caméra », `ui.stats` compte les deux replis ; aucune promesse retirée | résumé, §3.7, §4 (croquis), §9 (`ui.stats`), §13.5 (demande 1), §13.11, §14, ce tableau |

