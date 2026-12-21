# P8 — Éditeur complet et mode Play

| | |
|---|---|
| **But** | Achever l'éditeur né en P3b : ses outils spécialisés, ses vues multiples, son ouverture aux extensions, et un mode Play qui tourne dans un process enfant sans jamais emporter l'éditeur. |
| **Specs d'entrée** | `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, `pilotage-et-automatisation.md` |
| **Références Trillion3D** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/028-etudes-trillion3d-interface.md`, `trillion3d-actions-et-mcp.md` |
| **Designs à produire** | `editeur-complet.md`, `mode-play.md` |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P7 validé ; s'appuie sur P3b (premier éditeur, socle d'interface), P1 (commandes, réglages, réflexion, scène), P4 (assets), P7 (code de jeu, application) |

## Études d'entrée obligatoires (DEC-150)

Ces études de `docs/references/` sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (section « Techniques retenues par le tour de recherche »), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-etudes-etude-pnj-navigation.md` | panneaux et superpositions d'IA, test par scénarios (T-IA-10) |
| `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/002-etudes-etude-assets-streaming.md` | navigateur d'assets, état du cache, commandes `cook.*` et `asset.*` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/005-etudes-etude-matieres-eclairage.md` | éditeur de matière, peigne de cheveux |
| `docs/specs/P5-physique/027-physique/002-etudes-etude-physique.md` | panneau physique de l'éditeur, enregistrement et rejeu (T-PHY-16) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/002-etudes-etude-animation.md` | panneaux de coût et de motion matching, outils de débogage d'animation (T-ANI-16) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` | panneaux du séquenceur, de la file de rendu et des configurateurs, branchés sur les chantiers P6e et P11 (DEC-182) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md` | éditeur de mixage, auditeur « pourquoi inaudible », rayons visibles, sonie (T-AUD-11, T-AUD-12 ; DEC-186) |
| `etude-monde-ouvert.md` | panneau de monde, cook par cellule en fond, zones de travail signalées sans verrou (DEC-208), aperçu par graine, outils de terrain (T-MON-20) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/025-etudes-etude-interface-jeu.md` | Vello en module pour les panneaux vectoriels de l'éditeur (T-UI-6) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/002-etudes-etude-effets-visuels.md` | aperçu d'effets, enregistrement de graine, outil d'auteur à modules et graphe de valeurs (T-EFX-23 ; DEC-202) |
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/002-etudes-etude-code-de-jeu.md` | panneau d'état du rechargement et de ses erreurs, éditeurs de graphes de dialogue et de quêtes, éditeur de cartes d'entrées, minuteries et services interrogeables par commande (T-JEU-24, T-JEU-27 ; DEC-205) |
| `etude-editeur.md` | chantier principal de l'étude : Jouer en processus enfant à image partagée, session en direct par un hôte qui ordonne les commandes sans verrou de région, extensions Rust et WebAssembly sur une interface versionnée, graphes et courbes en un composant, index d'assets, blockout, panneaux d'IA en lecture seule par défaut ; brevets d'édition collaborative lus avant le design (T-EDI-1 à T-EDI-25 ; DEC-207 à DEC-210) |

## Ce que DEC-063 change

Le brief plaçait tout l'éditeur ici. Le mainteneur l'a fait naître en P3b : la vue 3D,
l'arbre de scène, l'inspecteur, l'annulation et le socle d'interface existent déjà, et
chaque chantier de P4 à P7 a livré son panneau. P8 fait ce qui ne pouvait pas se faire
avant : les outils qui demandent tout le moteur, et le mode Play, qui demande le code de
jeu de P7.

## Designs et crates

| Design | Contenu | Crates |
|--------|---------|--------|
| `editeur-complet.md` | Éditeur de graphe de matière (DEC-052), éditeurs d'assets spécialisés, vues 3D multiples et leurs modes d'affichage, ouverture de l'éditeur aux extensions d'un projet, cohérence de l'ensemble des panneaux livrés depuis P4, raccourcis et leurs contextes, travail à plusieurs sur un projet versionné | `t3dd_editor_tools` |
| `mode-play.md` | Process de jeu enfant, protocole éditeur ↔ jeu, synchronisation de l'état, affichage de l'image du jeu dans l'éditeur, reprise après crash du jeu | `t3dd_editor_protocol`, `t3dd_player` |

Si `editeur-complet.md` doit modifier le cœur du premier éditeur (`t3dd_editor`), il le
fait par un amendement de `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, validé comme tout amendement.

Deux sujets de ce périmètre avaient été ajoutés par un agent à la seconde revue :
l'ouverture de l'éditeur aux extensions d'un projet, et le travail à plusieurs sur un
projet versionné. Le mainteneur les a confirmés tous les deux le 2026-11-16 (DEC-088).

## Contraintes

- L'interface est bâtie sur le système d'interface du moteur, `t3dd_ui` (DEC-040) ; le
  brief imposait egui et egui_dock, le mainteneur les a retirés.
- La vue 3D est rendue par le moteur et affichée **sans copie**, sur le **même device
  GPU**. L'éditeur autour ne lui coûte rien de mesurable (DEC-039) : le banc de P3b est
  remesuré avec l'éditeur complet.
- Plusieurs vues possibles ; résolution de la vue indépendante de celle de l'interface.
- Redessin à la demande : rien n'est rendu si rien ne change.
- Le mode Play tourne dans un process enfant, connecté par protocole.
- L'interface est celle de l'éditeur web de Trillion3D : mêmes panneaux, même
  disposition, même style (DEC-019, DEC-081). Les identifiants du code sont à nous
  (DEC-018) ; un libellé affiché que l'éditeur web tiendrait encore de l'app de référence le jour du
  design est signalé à la porte.

## Défauts visés

| Défaut | Ce que P8 doit montrer |
|--------|------------------------|
| D11 | Tuer le process de jeu pendant un Play laisse l'éditeur intact et l'état récupérable. |
| D16 | Éditeur complet au repos : aucun rendu, coût CPU quasi nul, avec tous les panneaux ouverts. |
| D10 | Assets et code de jeu se rechargent à chaud depuis l'éditeur, y compris pendant un Play. |
| D9 | Le graphe de matière décrit une apparence, compilée en shader à la préparation des assets ; aucune logique de jeu ne s'y écrit. |
| D5 | Les éditeurs spécialisés viennent de la réflexion et des schémas ; aucun formulaire écrit à la main. |

## Techniques

| MUST dans la première version | SHOULD |
|-------------------------------|--------|
| T-GPU-4 (un seul device pour la scène et l'interface), T-PIL-1, T-PIL-2, T-PIL-3 | — |

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| C-5 éditeur immobile | `bench/editeur-au-repos` | remesuré, projet complet ouvert, tous les panneaux |
| Coût de l'éditeur sur la vue 3D (DEC-039) | `bench/editeur-vue-3d` | remesuré avec plusieurs vues ; l'écart doit rester dans le bruit de mesure |
| C-8 couverture de commande | test de parité étendu | chaque action de l'interface reliée à une commande |
| C-9 couverture des réglages | test dédié | les formulaires de l'éditeur sont tirés du schéma des réglages |
| Survie à un crash du jeu | test dédié | le process enfant est tué, l'éditeur continue |
| C-7 latence en mode Play | `bench/latence` | à travers le protocole |
| C-1, C-2, C-3, C-8, C-9 | — | toujours mesurés |

Exemple : `examples/p8-editeur-sans-fenetre` — ouvrir un projet, modifier une scène,
annuler, lancer un Play, récupérer une capture, le tout par commandes, sans fenêtre.

## Surface de commande

Tout ce que l'interface permet existe comme commande. P3b a livré les scènes, les
entités, les propriétés, les transactions, les vues et la disposition. P8 ajoute :

- Play : lancer, arrêter, mettre en pause, avancer d'un pas, ralentir ou accélérer, lire l'état
  du process ; jouer par commande (entrées et actions de jeu injectées, état de la partie lu,
  partie enregistrée et rejouée) pour qu'une IA teste, ajuste et corrige (PIL-13, DEC-132) ;
- graphe de matière : créer, relier, modifier, supprimer un nœud ; compiler ; lire les
  erreurs ;
- éditeurs spécialisés : ouvrir un asset dans son éditeur, lire et écrire ce qu'il édite ;
- extensions : lister, activer, désactiver ;
- projet : ouvrir, enregistrer, créer, fermer.

Le test de parité échoue si un bouton, un menu ou un raccourci n'est relié à aucune
commande.

## Points d'attention tirés des specs

- Dans l'app de référence, le Play par défaut tourne dans le process et sur le thread de l'éditeur.
  Le mode « nouveau process » n'est qu'un lancement détaché, sans protocole : le
  protocole éditeur ↔ jeu n'a **aucun équivalent à lire** et se conçoit entièrement.
- Hors premier plan, l'éditeur de l'app de référence se limite à quelques images par seconde, par un
  réglage actif par défaut.
- l'app de référence contient des greffons expérimentaux pour assistants IA, dont un qui simule
  des clics dans l'interface : l'aveu que les commandes sont fermées.
- La spec `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` n'a pas lu les éditeurs d'assets spécialisés ni l'extensibilité :
  sa section 15 le dit, et le chantier commence par compléter cette lecture. Lancer
  l'app de référence est permis pour en saisir le fonctionnement d'ensemble (DEC-068).

## Déroulé

1. Compléter la lecture de `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` pour les éditeurs spécialisés et l'extensibilité ;
   relire les specs ; lever les `[à vérifier]` décisifs.
2. Rédiger les deux designs, relecture de conformité, **STOP-design** pour chacun.
3. Après validation : implémenter par lots, mesurer.
4. `docs/specs/000-suivi/RAPPORT-P8.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Les deux designs portent `Statut : VALIDÉ`.
- [ ] Le test de crash passe ; l'éditeur complet au repos est mesuré.
- [ ] La vue 3D dans l'éditeur ne coûte pas plus que la même scène seule, mesure à l'appui.
- [ ] Le test de parité couvre toute l'interface.
- [ ] L'interface suit la charte de Trillion3D sous nos noms ; les écarts sont listés dans le rapport.
- [ ] L'exemple sans fenêtre déroule une session complète ; le rapport est déposé.
