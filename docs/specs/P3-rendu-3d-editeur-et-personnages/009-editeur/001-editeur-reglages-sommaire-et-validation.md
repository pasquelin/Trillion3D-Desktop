# Design — Régler le moteur depuis l'éditeur

| | |
|---|---|
| **Chantier** | P3b (la partie « réglages du moteur » de l'éditeur ; ses lots partent après l'entrée de l'éditeur dans `develop`, `editeur.md` §14.1, lot E2) |
| **Statut** | **VALIDÉ** le 2026-12-11 par le mainteneur (DEC-312) |
| **Validation par le mainteneur** | **Réponse du mainteneur au questionnaire du 2026-12-03** : « Je valide (Recommandé) » ; et pour la demande A (le niveau « Global ») : « Oui, ajoute-le (Recommandé) » (à écrire dans `reglages.md` par un architecte). Le bloc « Validation » du §16 reste à remplir par lui (règle : un agent ne l'écrit jamais). |
| **Date** | 2026-12-03 ; accordé le même jour avec `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` après sa conformité (`.claude/worktrees/comptes-rendus/conformite/editeur-reglages-conformite-2026-12-03.md` : 8 majeurs, 6 mineurs, tous versés) |
| **Specs d'entrée** | `docs/specs/000-etudes/009-editeur/etude-reference.md` (§14 : EX-5, EX-6, EX-24, EX-25, Q-12 ; §16 ; §17.2 ; §17.11 ; §18.1) ; `docs/specs/000-etudes/007-pilotage-et-automatisation/etude-reference.md` (EX-7, EX-21, EX-23, EX-24, INV-11, CL-28, CL-33, AUT-F19, AUT-F28, par `reglages.md` §2) ; `docs/regles/09-tout-pilotable.md` ; `docs/regles/10-tout-reglable.md` (REG-4, REG-7, REG-9, REG-14) |
| **Études et références** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/028-etudes-trillion3d-interface.md` (§4.12, §7.6, §7.6bis) ; les écarts voulus au web (`.claude/worktrees/comptes-rendus/interface/ecarts-voulus-au-web.md`, hors de git) |
| **Décisions qui l'encadrent** | DEC-063, DEC-072, DEC-080, DEC-101, DEC-131, DEC-145, DEC-236, DEC-264, DEC-265, DEC-266, DEC-275, DEC-277, DEC-285 ; la demande du mainteneur du 2026-12-03 (ci-dessous) ; DEC-315 point 7 (la page « Développement », décision intégrée 6, brouillon) |
| **Crates concernées** | `t3dd_editor` (la fenêtre Réglages, son lien à l'hôte du moteur) ; aucune crate neuve par ce design ; rien de neuf dans `t3dd_settings` sans les deux demandes du §13.5 ; par la page « Développement » (décision intégrée 6), la feature `dev-tools` de `t3dd_editor`, et, chacune par son design, `t3dd_settings` (demande O), `t3dd_command` (demande P), la crate que `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` choisira pour `project.*` et `t3dd_project` (demande S), la crate du transport par processus enfant que `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` crée (demande T ; l'éditeur la lie, avec l'option `federation` de `t3dd_command`, dès qu'il fédère l'outil `t3dd`, à partir du lot de la fenêtre des modules, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md` §3.2.2, livré compris ; `dev-tools` ne gouverne que le fournisseur `dev`, la page et la recherche du dépôt) et l'outillage `xtask` (demandes Q et T) |
| **Designs dont celui-ci dépend** | validés : `reglages.md` (amendements jusqu'au 25), `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` ; en brouillon : `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` (l'éditeur tel qu'il est, ses pas du §14.2), `011-affichage-a-l-ecran-et-latence` (le calibreur, A1.2 E et F) |
| **Code d'où il part** | `examples/p2-apercu/src/engine_settings.rs`, `config.rs`, `sample_data.rs`, `command.rs`, `session.rs`, branche `apercu/relecture`, tête `e018a112` (lus le 2026-12-03) ; `crates/t3dd_settings`, `crates/t3dd_engine` sur `develop` (`2e51dc7b`) |

**La demande du mainteneur** (2026-12-03, ses mots) : « faire la partie reglage du moteur dans leditor, pour
ne pas a avoir a tout faire d'un coup, il doit y en avoir enormement deja, il faut une partie dédier, je veux
savoir comment ca fonctionne il y a un fichier de config par projet ? un fichier par defaut ? en gros comment
on regle le moteur ? et comment on le save. et comment on fait des modif de reglage pour tel ou tel projet ?
[…] il y a quoi comme bonne pratique optimiser, performante et robuste sur ce sujet ? ». Plus tôt, confirmé
par lui : l'éditeur modifie **tous** les réglages du moteur **en temps réel** (règles 09 et 10, REG-7) ; les
mires servent à en voir l'effet (`011-affichage-a-l-ecran-et-latence`). Puis, transmis par l'agent qui conduit : « il
faudra aussi pouvoir regler les modules egalement hlod, lod..... par exemple les sonde pour la lumiere
reflets ..... tu vois de quoi je parle, on l'a pas encore mais on doit le prevoir ».

**Les choix du mainteneur** (2026-12-03, versés au corps le même jour ; ses mots) : « je veux des reglages
lissible avec une description..... en utilisant les components de forms.... reglage Default > global >
projet en hierachie tu vois la logique ? ». Et au questionnaire : une valeur changée sans rien choisir va
« **Dans ce projet** » ; les préférences de l'éditeur (thème, langue, disposition, raccourcis) vont « **En
global** », un projet pouvant en changer une pour lui. D'où, dans ce design :

- **la hiérarchie** : **Défaut** (le code) < **Global** (pour tous ses projets, sur ce poste) < **Projet**
  (`settings/project.toml`) ; le plus précis l'emporte ; **Essai** reste la séance, perdue à la fermeture
  (§3.4, §3.5) ; Global demande une source neuve au registre (demande A, §13.5), affichée « Global » et
  nommée `all_projects` dans le code et les commandes, parce que « global » nomme déjà une portée du
  registre (§3.4bis) ;
- **l'affichage** : chaque réglage lisible, son nom court traduit et une phrase de description, par les
  composants de formulaires existants (DEC-265), une marque qui dit d'où vient la valeur, un retour en un
  clic au niveau du dessus, une fenêtre à pages comme le web (§3.5, §3.6) ;
- les quatre questions du §13.4 sont fermées par ces choix.

Ce design ne touche à aucune promesse d'un design validé (DEC-264) : il dit comment la fenêtre Réglages de
l'éditeur devient un client complet du registre de réglages, par ses seules commandes `setting.*`, et en
quels petits pas.


## Parties du document

Le texte de ce design est rangé en parties ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [002-editeur-reglages-architecture.md](002-editeur-reglages-architecture.md) | 365 | 3. Architecture … 3.11 Table des chemins (DEC-142, DEC-148) |
| [003-editeur-reglages-surface-de-commande.md](003-editeur-reglages-surface-de-commande.md) | 96 | 9. Surface de commande … Dans l'éditeur |
| [004-editeur-reglages-ecarts-risques-et-questions.md](004-editeur-reglages-ecarts-risques-et-questions.md) | 80 | 13. Écarts, risques, questions ouvertes |
| [005-editeur-reglages-decoupage-en-lots.md](005-editeur-reglages-decoupage-en-lots.md) | 52 | 14. Découpage en lots |
| [006-editeur-reglages-hote-du-moteur.md](006-editeur-reglages-hote-du-moteur.md) | 81 | L'hôte du moteur dans l'éditeur et le lien de la fenêtre (lot L1) |
| [007-editeur-reglages-lignes-cible-et-provenance.md](007-editeur-reglages-lignes-cible-et-provenance.md) | 107 | Pièces des lignes de réglage, cible d'écriture, titre, marque de niveau et provenance (lots L2b, L2, L3) |
| [008-editeur-reglages-page-developpement.md](008-editeur-reglages-page-developpement.md) | 120 | La page « Développement » |

## Résumé pour le mainteneur (une page)

**Comment on règle le moteur.** Chaque valeur du moteur est déclarée une fois dans le code, avec son
défaut, ses bornes, son unité, sa phrase d'aide et le moment où elle prend effet. Il n'y a **pas de
fichier « par défaut »** : le défaut est dans le code, et la commande `setting.describe` le dit avec sa
raison. Au-dessus du défaut, la hiérarchie que vous avez choisie, **Défaut < Global < Projet**, le plus
précis gagnant ; les autres niveaux n'apparaissent sur une ligne que lorsqu'ils donnent une valeur :

| Du plus faible au plus fort | Où | Pour qui |
|-----------------------------|----|----------|
| **Défaut** | dans le code | tout le monde |
| **Global** (neuf, demande A) | un fichier à vous, hors de tout projet, sur ce poste | vous, dans tous vos projets ; jamais dans un jeu livré |
| **Projet** | `settings/project.toml`, dans le dossier du projet, versionné avec lui | toute l'équipe de ce projet |
| une plateforme | `settings/platforms/<nom>.toml` du projet, quand la machine y correspond | ce projet sur telle sorte d'appareil |
| la scène | la table `[settings]` du document de scène d'un monde | ce monde-là |
| le joueur | le fichier du joueur : dans un jeu livré, ses choix ; dans l'éditeur, un fichier hors du projet, un par projet | le joueur (et vos préférences d'éditeur changées pour ce projet seul) |
| **Essai** (la séance) | en mémoire : la ligne de commande, les commandes, la fenêtre | jusqu'à la fermeture |

**Ce que fait l'éditeur aujourd'hui** (lu dans son code) : sa fenêtre Réglages montre plus de 300 réglages
du moteur et 59 lignes d'exemple, mais **sur une copie privée** du registre, construite à l'ouverture,
**sans lire aucun fichier** et sans que rien du moteur ne tourne dessus : changer une valeur n'a **aucun
effet**, et rien n'est enregistré. Le choix « Projet / Cette scène » de l'en-tête n'écrit nulle part.

**Ce que ce design décide.**

1. **La fenêtre devient un client du vrai moteur.** L'éditeur ouvre l'hôte du moteur (la même façade que
   le programme de réglages sans fenêtre, `t3dd_engine::start`), qui lit les fichiers du projet et le
   fichier global et celui du joueur ; la fenêtre ne parle qu'à lui, par les commandes `setting.*` : ce qu'elle montre est
   ce que le moteur prend, et un agent ou un terminal voit et fait exactement pareil.
2. **On choisit où ça va, et c'est toujours visible.** En haut de la fenêtre : « Enregistrer : Global ·
   Ce projet · Essai ». Sans rien choisir, un réglage du moteur ou d'un module va **dans ce projet**, une
   préférence de l'éditeur **en global** (vos choix). Comme l'éditeur étudié (`docs/specs/000-etudes/009-editeur/etude-reference.md`
   §17.11), une valeur changée est prise **aussitôt** ; à la fin du geste (curseur relâché, saisie
   validée), elle est écrite **une fois** dans le fichier choisi, la version d'avant gardée. Pendant qu'un
   curseur bouge, rien n'est écrit sur le disque.
3. **Chaque ligne est lisible et dit d'où vient sa valeur** : son nom court traduit, une phrase de
   description dessous, son contrôle de formulaire (les composants existants), une marque Défaut · Global
   · Projet (ou plateforme, scène, joueur, essai, niveau de qualité quand ils la donnent), et un bouton qui
   revient en un clic au niveau du dessus ; au survol, ce qui la cache, ce qui reviendrait, et si elle
   attend un rechargement.
4. **Les réglages des modules apparaissent sans code d'éditeur par module** : LOD, LOD hiérarchique,
   sondes de lumière et de reflets, et tout module à venir, lus dans le registre, rangés par module. Un
   module que le projet ne prend pas n'y est pas ; un module pris mais éteint y est, et se règle.
5. **Les valeurs propres à un objet** (le niveau de détail d'un maillage, le rayon d'une sonde posée dans
   la scène) **ne sont pas des réglages du moteur** : ce sont des propriétés de l'objet, réglées dans le
   panneau Détails, annulables, enregistrées avec la scène ou l'asset.

**Les pas** (§14) : douze petits lots, rangés dans la file unique de l'éditeur (`editeur.md` §14.2) : le
premier branche la fenêtre sur le vrai moteur, le deuxième fait la hiérarchie Défaut < Global < Projet et
l'enregistrement, puis les pièces de formulaire qui manquent, puis chaque ligne lisible qui dit d'où vient
sa valeur, puis les titres lisibles écrits dans chaque partie du moteur ; ensuite les pages des modules, la
recherche, les versions d'avant, la scène, les plateformes et niveaux, les demandes des agents, le banc.

**Ce qui vous revient** : la validation de ce design, et celle de la demande A (la source « Global » dans
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, une septième source, qui change une promesse d'un design validé). Vos quatre questions sont
tranchées (§13.4).

## 1. Objectifs et non-objectifs

**Objectifs.**

- Dire ce que la fenêtre Réglages de l'éditeur fait déjà face au système des réglages, vérifié dans le
  code (§3.1).
- Faire de la fenêtre un client complet du registre (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) : tout réglage déclaré se lit et se
  change en direct, sauf ceux de compilation, qui se lisent et disent comment ils se changent (§3.2,
  §3.3).
- Tenir la hiérarchie choisie par le mainteneur, Défaut < Global < Projet, et laisser la personne choisir
  où une valeur est gardée : en global (pour tous ses projets, sur son poste), dans ce projet (partagé), ou
  en essai (perdu à la fermeture) ; et le dire sur chaque ligne (§3.4, §3.5).
- Accorder Global avec la couche du joueur du moteur, sans les confondre (§3.4bis).
- Montrer la provenance complète d'une valeur, ce qui la masque, ce qui attend un rechargement (§3.5).
- Construire les pages des réglages **depuis les déclarations**, pour qu'un module, présent ou à venir,
  n'écrive aucune ligne d'interface (§3.6).
- Tracer la frontière entre réglage du moteur et propriété d'un objet (§3.7).
- Tenir les bonnes pratiques de robustesse et de vitesse : rien pendant les images, aucune allocation par
  image, aucun verrou, écritures sûres avec la version d'avant, fichiers texte comparables (§3.8, §5, §6).
- Découper en petits lots, chacun avec ses essais et la faute que chaque essai attrape (§14).

**Non-objectifs, et où ils sont traités.**

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Le registre, ses sources, ses fichiers, ses commandes | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (validé) : ce design n'en est qu'un client ; deux demandes au §13.5 |
| Les réglages propres à l'éditeur (`editor.*`, `controls.look.*`) : leur liste et leurs défauts | `editeur.md` §9, déclarés aux lots E1 et E2 (DEC-236), la disposition au pas 5 (`editeur-disposition`) ; ils apparaissent ici d'eux-mêmes par §3.6 |
| Appliquer chaque valeur aussitôt, Annuler et OK au pied de la fenêtre | `011-affichage-a-l-ecran-et-latence`, A1.2 F, lot `calibreur` temps 0 (`editeur.md` §14.2, pas 7) : ce design le reprend sans le refaire |
| Envoyer les valeurs aux mires qui tournent dans leur propre programme | `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` A1.2 E (2) et (3) ; ce design ne change que E (1), A1.4 et la part « fichiers » du temps 1 du calibreur, par demande (§13.5, demande D) |
| Les niveaux de rendu eux-mêmes (leurs noms, leurs groupes, leurs valeurs) | `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (P3) ; la page « Niveaux » du lot L8 les montre par les commandes de profils |
| L'inspecteur des objets (panneau Détails) | `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` pas 11 (P3b) et T-EDI-5 ; ce design n'en fixe que la frontière (§3.7) |
| La surveillance des fichiers sur le disque | P4 (`docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md`), comme le dit `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §1 ; ici, un contrôle quand la fenêtre reprend la main (§3.8) |

**En quoi la fenêtre fait mieux que l'app de référence.**

| Ce que la fenêtre fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Chaque ligne dit son niveau** (Défaut, Global, Projet ; et plateforme, scène, joueur, essai, niveau choisi quand ils la donnent), ce qui la masque et ce qui reviendrait ; une valeur écrite sous une source plus forte le dit **avant** d'être écrite | AUT-F19, AUT-F28 (priorités à trous, provenance illisible) ; CL-28 (le refus par priorité ne va qu'au journal) | essais `an_all_projects_value_under_a_project_value_says_so_before`, `each_line_names_the_source_that_gives_its_value` (L2, L3) |
| **Une valeur qui attend un rechargement montre les deux valeurs** (celle qui tourne, celle qui attend) et la cible ; l'éditeur étudié signale seulement « redémarrage nécessaire » (§17.11) et le perd au redémarrage | CL-33 ; `docs/specs/000-etudes/009-editeur/etude-reference.md` §17.11 | essai `a_value_waiting_for_a_reload_shows_both_values_and_its_target` (L3) |
| **Un geste écrit le fichier une fois**, hors des images, sa version d'avant gardée ; l'effet se voit pendant le geste | §17.11 (écrit à chaque changement) | essai `a_drag_writes_the_project_file_once_with_one_previous_version` ; banc `bench/editeur-reglages`, scénario « glisser » (§12) |
| **Toute action de la fenêtre est une commande `setting.*`**, la même au terminal, par MCP, par UTCP ; aucune n'existe que par la fenêtre | EDT-F12 ; §16 de la spec (« pas de commande à chaud » pour la taille de l'historique) | parité des surfaces (C-8, T-PIL-3) ; garde `the_settings_window_calls_only_setting_commands` (L1) |
| **Aucune ligne d'interface écrite par un module** : ses pages viennent de ses déclarations | REG-9 ; EDT-F28 (valeurs figées sans réglage) | essai du module d'essai `a_module_declares_its_settings_and_the_window_shows_them_without_editor_code` ; garde `no_source_of_the_settings_window_names_a_domain` (L4) |

**C-10 et C-11.** La fenêtre ne dessine pas l'image du monde. Sa part de C-10 : **ne rien coûter aux
images**, fenêtre fermée ou ouverte au repos (aucune image demandée, aucun appel), et pendant un geste au
plus une écriture de séance par lot de service de l'hôte, jamais une écriture de fichier ; la mire
`editor-cadence` (`mires.md` §3.5, jouée dans l'éditeur au seul pas 3b d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`) jouée fenêtre ouverte, curseur tiré, ne doit montrer aucun écart d'image
au-delà de 1,5 période. Sa part de C-11 : laisser régler **toute** valeur qui touche l'image, en direct, à
côté de son effet (le calibreur, `011-affichage-a-l-ecran-et-latence`) ; elle n'abaisse aucune valeur d'elle-même.

## 2. Exigences reprises des specs

| Exigence | Source | Prise en compte |
|----------|--------|-----------------|
| EX-5 toute action est une commande | `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` (spec) §14 | §9 : la fenêtre n'appelle que `setting.*`, `scene.setting.*`, `backup.*`, `module.*`, `confirmation.*` ; les deux commandes `editor.setting.*` d'aujourd'hui disparaissent (L1) |
| EX-6 l'état se lit par commande (« réglages ») | spec §14 | §9 : `setting.list`, `setting.get`, `setting.source.list`, `setting.pending.list` ; la cible choisie de la fenêtre est le réglage `editor.settings.save_target`, lu par `setting.get` |
| EX-24 rien en dur | spec §17.9 | §9 « Réglages » : un réglage neuf, le reste repris de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ; aucune liste de domaines écrite dans l'éditeur (§3.6) |
| EX-25 ouvrir un réglage par commande | spec §17.9 | `editor.settings.open {name?}` ouvre la fenêtre sur la ligne nommée ; la commande reçoit tous ses arguments (`page?`, `search?`, `name?`) au pas 2 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, une seule extension (§9) |
| Q-12 persistance des réglages d'éditeur | spec §14 | en **Global** (choix du mainteneur) : le fichier Global, hors de tout projet (source `all_projects`, demande A, §13.5) ; changée pour un projet seul : le fichier du joueur de ce projet, hors du projet, jamais le projet versionné (T-EDI-6, §3.4bis) |
| §17.11 pas d'Appliquer ; « redémarrage nécessaire » signalé | spec §17.11 | §3.4 (écrit aussitôt, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` A1.2 F) ; §3.5 (mieux : les deux valeurs et la cible) |
| EX-7 sources hiérarchisées, tracées, retirables | `pilotage-et-automatisation.md` | §3.5 : la source de chaque ligne, retirer une source par ligne |
| EX-21 provenance, valeur qui reviendrait, refus expliqué | idem | §3.5 : `setting.source.list` en bulle et en volet |
| EX-23 choix de l'utilisateur distingué, retirable, enregistrable | idem | §3.4 : la cible « Global » pour les choix de l'auteur, la couche du joueur pour ceux du joueur (§3.4bis) ; retirer par ligne, en un clic |
| EX-24 (pilotage) liste, bornes, unité, attente de rechargement, schéma pour les formulaires | idem | §3.6 : formulaires tirés de `setting.get_schema` ; demande B (§13.5) pour les titres et catégories |
| REG-4 même registre pour fichier, ligne de commande, commande, éditeur | règle 10 | §3.2 : la copie privée disparaît ; une seule source de vérité (DEC-072) |
| REG-7 à chaud par défaut ; rechargement et build déclarés avec la raison | règle 10 | §3.4, §3.5 : effet aussitôt ; rechargement montré et proposé ; build lu, avec sa raison |
| REG-9 l'éditeur tire ses formulaires du schéma | règle 10 | §3.6 |
| REG-14 jamais sans effet en silence | règle 10 | §3.4 : l'essai à blanc nomme la source qui masquerait, avant l'écriture |
| « Dans l'éditeur » de `reglages.md` §9 : formulaires du schéma, validation par essai à blanc, source gagnante et accès à la provenance, masqué ou ramené par une limite montré, attente de rechargement dite | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | §3.4, §3.5, §3.6 : chacun de ces points a son lot (L2, L3, L4) |

**Questions de la spec.** Q-12 : ci-dessus. Les autres questions de `docs/specs/000-etudes/009-editeur/etude-reference.md` ne touchent
pas la fenêtre Réglages ; `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` (le design) y répond.

## 3. Architecture
[002-editeur-reglages-architecture.md](002-editeur-reglages-architecture.md)
### 3.1 Ce qui existe, vérifié dans le code (tête `e018a112` de `apercu/relecture`)
[002-editeur-reglages-architecture.md](002-editeur-reglages-architecture.md)
### 3.2 La fenêtre, client de l'hôte du moteur
[002-editeur-reglages-architecture.md](002-editeur-reglages-architecture.md)
### 3.3 La valeur changée : aussitôt, puis gardée une fois
[002-editeur-reglages-architecture.md](002-editeur-reglages-architecture.md)
### 3.4 Où une valeur est gardée : la hiérarchie et la cible
[002-editeur-reglages-architecture.md](002-editeur-reglages-architecture.md)
### 3.4bis Global et la couche du joueur : deux choses différentes
[002-editeur-reglages-architecture.md](002-editeur-reglages-architecture.md)
### 3.5 Chaque ligne est lisible et dit d'où vient sa valeur
[002-editeur-reglages-architecture.md](002-editeur-reglages-architecture.md)
### 3.6 Les pages : tirées des déclarations, sans code par module
[002-editeur-reglages-architecture.md](002-editeur-reglages-architecture.md)
### 3.7 Réglage du moteur ou propriété d'un objet : la frontière
[002-editeur-reglages-architecture.md](002-editeur-reglages-architecture.md)
### 3.8 Les bonnes pratiques retenues
[002-editeur-reglages-architecture.md](002-editeur-reglages-architecture.md)
### 3.9 Module au choix ou socle (DEC-101)
[002-editeur-reglages-architecture.md](002-editeur-reglages-architecture.md)
### 3.10 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)
[002-editeur-reglages-architecture.md](002-editeur-reglages-architecture.md)
### 3.11 Table des chemins (DEC-142, DEC-148)
[002-editeur-reglages-architecture.md](002-editeur-reglages-architecture.md)
## 4. API publique

Aucune API publique entre crates : tout est dans `t3dd_editor`, et la fenêtre n'emploie que des
commandes. Esquisses internes (pour dire la forme, pas pour la figer) :

```rust
// crates/t3dd_editor/src/engine_host.rs (L1)
pub(crate) struct EngineHostLink { /* the host's command registry, the window's call source, the topics */ }
impl EngineHostLink {
    pub(crate) fn open(project: &Path, sets: &'static [&'static SettingSetDecl]) -> Result<Self, EngineError>;
    pub(crate) fn call(&mut self, name: &str, args_json: &str) -> CallTicket;   // never blocks
    pub(crate) fn take_answers(&mut self, out: &mut Vec<Answer>);              // filled again in place
    pub(crate) fn stop(self) -> StopReport;                                     // at the editor's close
}

// crates/t3dd_editor/src/settings_target.rs (L2)
pub(crate) enum SaveTarget { AllProjects, Project, Trial, Scene }   // AllProjects is shown "Global"
pub(crate) struct LineGesture { /* one value in flight, the last value waiting, the target */ }
```

## 5. Modèle d'exécution

| Travail | Fil | Quand |
|---------|-----|-------|
| boucle de service de l'hôte (tâche de réglages S1, commandes, modules S3) | le fil de l'hôte, nommé, créé par l'éditeur à son démarrage (L1) avant que l'ordonnanceur de l'hôte n'existe : un fil dédié listé (§3.2), le seul que ce design ajoute, retiré quand la demande H à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` est tenue | à chaque appel, réponse de travail ou échéance ; il dort au repos (`docs/help/en/commands-and-automation/settings-host.md`, « What it costs ») |
| écriture des fichiers | tâches de fond de l'ordonnanceur de l'hôte (`persist`) | après la pose dans la source |
| la fenêtre : lignes, contrôles, dessin | le fil principal de l'éditeur | à un événement ; le dessin, seulement quand une ligne change |
| la boucle de l'éditeur, réveillée par une réponse | le fil principal | quand la file de sortie de la source de la fenêtre reçoit une réponse ou un sujet |

Aucun point de synchronisation sur le chemin d'une image : la fenêtre envoie et lit des messages. La vue 3D
de l'éditeur, quand elle lira des réglages (pas 10 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`), les lira dans les copies publiées de
son monde (`reglages.md` §3.9), jamais dans la fenêtre.

## 6. Mémoire

- Les lignes (une par réglage) sont faites à l'ouverture : nom, titre, mots de recherche, contrôle,
  marque de niveau, valeur en mots. Pour 10 000 réglages, de l'ordre de quelques mégaoctets `[à mesurer :
  bench/editeur-reglages, scénario « ouverture »]` ; rendues à la fermeture.
- Une réponse met à jour sa ligne en place (le texte de la valeur réécrit dans la place réservée de son
  champ, `TEXT_BYTES`) : **0 allocation** pour un nombre, un booléen, un choix ; un texte plus long que la
  place réservée alloue une fois, hors image.
- La provenance d'une ligne est lue au survol et gardée jusqu'à la fermeture ou au prochain
  `setting.changed` qui la touche.
- La file des réponses est vidée dans un tableau gardé (`take_answers`), jamais refait.
- **Un envoi pendant un geste n'alloue rien** : les arguments s'écrivent dans un tampon gardé par la ligne,
  et l'enveloppe est réemployée par le registre (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` pas 1b, et l'amendement de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
  qu'il attend : l'enveloppe, la boîte des arguments et celle de la réponse rendues à la source et
  réemployées ; la copie JSON des arguments écrite dans la réserve du journal de la séance). **D'ici le pas
  1b**, chaque envoi alloue (`Registry::call` fait un `Box<Envelope>`, `gate.rs` l. 660 ; la copie JSON
  des arguments, l. 883 à 899 ; la boîte de la réponse, l. 902), au plus une fois par réponse revenue
  (une seule valeur en vol par ligne) : écart déclaré (§13.1), comme celui de la caméra d'`editeur.md`.
  L1 ne l'attend pas : sinon toute la suite des réglages, et le pas 3 derrière elle, attendraient une
  précision d'un design validé. L'essai `a_settings_drag_allocates_nothing_per_value` entre avec celui
  des deux lots, L1 ou le pas 1b, qui est fusionné le second.
- Quand rien ne change : aucun appel, aucune réponse, aucune image.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | non | sans objet : la fenêtre ne tient aucune donnée de jeu ; ses lignes sont des valeurs simples, sans `Rc` ni `Arc` | revue |
| D2 | oui | la fenêtre ne fait pas attendre le fil principal : chaque appel rend aussitôt, la réponse revient plus tard ; l'hôte sert sur son propre fil | essai `the_window_never_waits_for_an_answer` (L1) : un hôte qui répond en 200 ms n'allonge aucune image de l'éditeur |
| D3 | non | sans objet : aucune simulation ni rendu ici | — |
| D4 | oui | aucune allocation par image ; une réponse scalaire n'alloue rien ; un envoi pendant un geste n'alloue rien dès le pas 1b d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` (d'ici là, au plus une allocation par réponse revenue, écart déclaré, §6) | `a_value_answered_updates_its_line_without_allocating` (L1) ; `a_settings_drag_allocates_nothing_per_value` (L1 ou pas 1b, le second fusionné) |
| D5 | oui | les formulaires viennent du schéma construit une fois au gel ; les textes de la réflexion seulement là où l'éditeur les lit (option `descriptions`) | essai du module d'essai (L4) |
| D6 | non | sans objet | — |
| D7 | non | sans objet | — |
| D8 | non | sans objet | — |
| D9 | non | sans objet | — |
| D10 | oui | changer un réglage ne demande ni compilation ni relance (sauf un réglage de build, dit) ; un rechargement de module se fait d'un bouton | essai `a_value_waiting_for_a_reload_shows_both_values_and_its_target` (L3) |
| D11 | oui | une mire qui plante ne touche pas la fenêtre (elle tourne dans son programme, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` A1.2 D) ; un hôte qui refuse de démarrer laisse l'éditeur ouvert, la fenêtre disant pourquoi | essai `a_host_that_cannot_start_leaves_the_window_saying_why` (L1) |
| D12 | non | sans objet | — |
| D13 | oui | aucune lecture ni écriture de fichier sur le fil de la fenêtre : tout passe par l'hôte, en tâche de fond | revue ; essai `a_drag_writes_the_project_file_once_with_one_previous_version` (L2) |
| D14 | oui | tout reste dans `t3dd_editor` ; aucune API publique neuve ; aucun générique entre crates | revue ; C-1 de l'éditeur |
| D15 | oui | une valeur prend effet au lot de service suivant (sous une image en régime ordinaire, `reglages.md` §3.10) ; une seule valeur en vol par ligne : la dernière valeur n'attend jamais derrière une file | banc `bench/editeur-reglages`, scénario « glisser » : délai entre la valeur affichée et la valeur prise, p50 et p99 |
| D16 | oui | fenêtre ouverte au repos : ni image, ni appel, ni réveil ; une ligne n'est redessinée que si sa valeur ou sa marque change | `the_open_settings_window_at_rest_asks_no_image_and_no_call` (L1) |

Défauts locaux relevés par les specs :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| AUT-F19, AUT-F28 (provenance illisible, priorités à trous) | la marque de niveau et la provenance de chaque ligne (§3.5) | `each_line_names_the_source_that_gives_its_value` (L3) |
| CL-28 (refus par priorité au journal seulement) | l'essai à blanc nomme la source qui masquerait, avant l'écriture (§3.4) | `an_all_projects_value_under_a_project_value_says_so_before` (L2) |
| CL-33 (redémarrage attendu illisible) | les deux valeurs et la cible (§3.5) | essai de L3 |
| EDT-F12 (commandes d'interface sans nom) | la fenêtre n'appelle que des commandes nommées | garde de L1 |
| EDT-F28 (valeurs figées) | aucune liste de domaines ni de pages en dur ; un seul réglage neuf | garde `no_source_of_the_settings_window_names_a_domain` (L4) |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-REG-1` registre unique, lu sans coût | MUST | oui | la copie privée disparaît ; la fenêtre est un client du registre de l'hôte | mesuré ici après L1 |
| `T-REG-2` niveaux de rendu | MUST | plus tard (L8, après `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md`) | la page « Niveaux » par `setting.selector.list`, `setting.profile.*` | conçu sans être mesuré |
| `T-REG-3` couverture des réglages en CI | MUST | oui | C-9 inchangé (défaut, bornes, description) ; un réglage sans titre est compté et publié par `setting.coverage.check` (avertissement, jamais un échec ; demande B), visé à zéro après L4b | mesuré ici |
| `T-REG-4` schéma écrit dans le projet | SHOULD | oui (inchangé) | la fenêtre écrit par les commandes qui gardent la ligne `#:schema` | mesuré ici |
| `T-REG-5` lecture d'un réglage sans coût | MUST | sans objet ici | la fenêtre ne lit pas dans un système chaud | — |
| `T-PIL-1` registre de commandes unique | MUST | oui | la fenêtre n'emploie que des commandes `setting.*` | mesuré ici |
| `T-PIL-2` mode sans fenêtre | MUST | oui | tout ce que fait la fenêtre se fait sans elle, par les mêmes commandes | mesuré ici |
| `T-PIL-3` parité des surfaces | MUST | oui | aucune commande propre à la fenêtre pour un réglage | au pas 3 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` |
| `T-PIL-5` texte non fiable marqué | MUST | oui | les valeurs venues d'un fichier sont montrées comme du texte, jamais jouées | mesuré ici |
| `T-EDI-3` toute action est une commande, l'auteur inscrit | MUST | oui | source d'appels de la fenêtre : auteur `Person`, origine `Local` | mesuré ici |
| `T-EDI-5` inspecteur par réflexion | MUST | frontière seulement (§3.7) | l'inspecteur est au pas 11 d'`editeur.md` | conçu sans être mesuré |
| `T-EDI-6` disposition, raccourcis, échelles : réglages de la personne ou du poste, jamais du projet | MUST | oui | les préférences de l'éditeur vont « En global » par défaut (choix du mainteneur ; source `all_projects`), une exception par projet dans le fichier du joueur de ce projet, hors du projet ; jamais `settings/project.toml` (§3.4) ; demande A | conçu sans être mesuré |
| `T-EDI-8` recherche par la même surface que `command.search` | SHOULD | en partie (L5) | la recherche de la fenêtre filtre ses lignes sur place ; `setting.search` reste la recherche des agents ; leurs résultats sont comparés par un essai | conçu sans être mesuré |

### État de l'art

Recherche faite le 2026-12-03.

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Deux portées visibles (personne, espace de travail), un filtre « modifiés », une marque sur chaque réglage changé et une marque « modifié ailleurs » | éditeur de code de Microsoft, documentation « User and workspace settings » (https://code.visualstudio.com/docs/configure/settings, lue le 2026-12-03) ; notes de version 1.69 (https://code.visualstudio.com/updates/v1_69) | aucun en images par seconde ; la personne sait où va sa valeur et ce qui la cache | oui, dépassé : la hiérarchie Défaut < Global < Projet, la cible toujours visible, la marque de niveau et la provenance entière (§3.4, §3.5), les filtres `@modifié` et `@masqué` (L5) | essais de L2, L3, L5 |
| Réglages du projet écrits aussitôt dans le fichier de configuration par défaut du projet, à chaque changement ; certaines pages ne s'écrivent qu'au bouton « définir comme défaut » ; un fichier en lecture seule (gestion de versions) n'est pas écrit | documentation de l'app de référence « Project Settings » (page en ligne de l'app de référence, lue le 2026-12-03) ; « Configuration Files » (page en ligne de l'app de référence) ; rapport d'incident (page en ligne de l'app de référence, fiche UE-97273) | aucun | oui, dépassé : une seule règle pour toutes les pages (aucune page à bouton), une écriture par geste au lieu d'une par changement, et un fichier qu'on ne peut pas écrire le dit sur la ligne (`command.conflict`, erreur de `persist`) | `a_drag_writes_the_project_file_once_with_one_previous_version` ; `a_project_file_that_cannot_be_written_says_so_on_the_line` (L2) |
| Réglages avancés cachés derrière un interrupteur ; flèche de retour au défaut par réglage ; valeurs par plateforme et par sorte de build par étiquettes | Godot, « Project Settings » (https://docs.godotengine.org/en/stable/tutorials/editor/project_settings.html) et « Feature tags » (https://docs.godotengine.org/en/stable/tutorials/export/feature_tags.html), lues le 2026-12-03 | aucun | flèche de retour : oui (existe) ; valeurs par plateforme : oui, par les fichiers de plateforme du moteur (L8) ; interrupteur « avancé » : **non** (rien n'est caché : la recherche et les filtres le remplacent, et cacher une valeur qui change l'image contredirait « tous les réglages en temps réel ») | — |
| Remplacer un fichier sans le perdre : fichier temporaire à côté, synchronisation, renommage, synchronisation du dossier | fil « How to write/replace files atomically? » (https://users.rust-lang.org/t/how-to-write-replace-files-atomically/42821), lu le 2026-12-03 | aucun en images ; aucune perte à une coupure | oui, déjà tenu par `persist` (`persist.sync`, `File::sync_all`, `crates/t3dd_command/src/persist.rs`) | essais de `persist` (existants) |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| une seule fenêtre Réglages à pages (Apparence, Navigation, Raccourcis, Rendu, Moteur, Compte, MCP), navigation à gauche, lignes à droite (`trillion3d-interface.md` §4.12, §7.6bis) | retenu : une fenêtre, l'aspect du web (DEC-081) ; les pages du moteur et des modules viennent des déclarations | essai du module d'essai (L4) |
| un module éteint fait disparaître ses pages de réglages (`trillion3d-interface.md` §7.6) | dépassé : pris mais éteint, il reste visible et réglable (`reglages.md` §3.2, demande du mainteneur) ; seul un module absent n'a pas de page | essai du module d'essai, état « éteint » (L4) |
| le piège « réglage sans effet » et la table des écritures par niveau (étude des niveaux de rendu, citée par `reglages.md` §3.4 et §3.14) | dépassé : la marque « Niveau X » et la provenance disent quel niveau donne la valeur ; une valeur à la main bat le niveau | `each_line_names_the_source_that_gives_its_value` (L3) |
| l'aide qui dérive du code (même étude, citée par `reglages.md` §3.14) | retenu : la bulle d'une ligne est la phrase de la déclaration, lue dans le schéma | essai du module d'essai |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| la fenêtre Réglages de l'éditeur | perdue | elle n'entre dans aucun jeu (T-EDI-2) |
| les fichiers qu'elle écrit (projet, plateformes) | gardés | leur conversion est à `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` (P8b), comme pour tout fichier de réglages |
| le fichier Global et le fichier du joueur de l'éditeur | perdus | ils ne quittent pas le poste ; Global n'entre jamais dans un jeu (§3.4bis) |

## 9. Surface de commande
[003-editeur-reglages-surface-de-commande.md](003-editeur-reglages-surface-de-commande.md)
### Réglages
[003-editeur-reglages-surface-de-commande.md](003-editeur-reglages-surface-de-commande.md)
### Dans l'éditeur
[003-editeur-reglages-surface-de-commande.md](003-editeur-reglages-surface-de-commande.md)
## 10. Stack et dépendances

Une dépendance neuve pour la crate, déjà dans son arbre : `serde_json` (décision intégrée 1, point 3). La fenêtre emploie aussi ce que l'éditeur et le moteur ont déjà : `t3dd_engine` (la
façade, déjà une dépendance de l'éditeur pour ses ensembles), `t3dd_command`, `t3dd_settings`, `rfd` pour
les boîtes du système (déjà retenue par `editeur.md` §10).

| Besoin du moteur (et le chantier où il arrive) | Candidate retenue | Autre candidate | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------------|-----------------|-----------------------------------------------|
| un hôte du moteur dans l'éditeur (P3b) | la façade `t3dd_engine::start_declaring` (décision intégrée 1, point 1 ; `core.md` amendement [`061-un-hote-sans-piste-recoit-les-declarations-des-modules`](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/061-un-hote-sans-piste-recoit-les-declarations-des-modules.md)) | refaire le démarrage dans l'éditeur | la façade fait tout (faits, fichiers, déclarations des modules, gel, service) |
| lire le schéma JSON de `setting.get_schema` (P3b) | `serde_json` (décision intégrée 1, point 3) | une forme typée de l'index, demandée à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | — |
| boîtes « exporter » et « importer » (P3b) | `rfd` (déjà là) | — | — |

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `serde_json` (décision intégrée 1, point 3) | 1.0.154 (`[workspace.dependencies]`) | `preserve_order`, `float_roundtrip` (celles du workspace) | MIT OR Apache-2.0 | `foldhash`, `indexmap`, `itoa`, `memchr`, `serde`, `serde_core`, `zmij` (`Cargo.lock`) : permissives, déjà admises par `cargo deny` dans l'arbre du workspace (liste blanche de `deny.toml`) | retenue ; déjà dans l'arbre de l'éditeur par `t3dd_command` et `t3dd_reflect` |
| `process-wrap` (décision intégrée 6, point 6 ; la crate du transport, demande T, sous Windows seulement) | `=11.1.0`, épinglé dans `[workspace.dependencies]` | `default-features = false`, `std`, `job-object`, `kill-on-drop` ; dépendance de la seule cible `cfg(windows)` | MIT OR Apache-2.0 | sous Windows : `windows` 0.101 et ses crates (`windows-core`, `windows-link`, `windows-result`, `windows-strings`, et deux macros procédurales, `windows-implement`, `windows-interface`), `indexmap` (déjà dans l'arbre) : MIT OR Apache-2.0 ; `nix`, tiré par `std` sous Unix seulement, n'entre pas (la crate ne prend `process-wrap` que sous Windows) | retenue ; le relecteur de la troisième conformité de la décision intégrée 6 a fait tourner `cargo deny` dans un projet d'essai jetable, avec le `deny.toml` du dépôt, en tirant `process-wrap` 11.1.0 (`std`, `job-object`, `kill-on-drop`) sous Windows : `bans ok, licenses ok, sources ok`, puis a effacé le projet et le cache ; téléchargement soumis à l'accord du mainteneur (condition de départ de L3c) ; coût de construction (D5) au point 14 |
| `rustix`, option `process` (décision intégrée 6, point 6 ; la crate du transport, sous Unix seulement) | la clé de l'espace de travail (1.1.6) | l'option `process` ajoutée dans la ligne de la crate (les options s'ajoutent à celles de la clé : `thread`, `std`, `time`) ; dépendance de la cible `cfg(unix)` | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | aucune crate de plus : l'option ne tire que du code de `rustix` | retenue ; déjà admise par `cargo deny` dans l'arbre |

### Frontières non Rust

Aucune. La fenêtre est du Rust sûr ; ce qui touche au système passe par `rfd` et `winit`, déjà retenus par
`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Garder la copie privée du registre dans l'éditeur | elle existe, elle marche pour montrer | elle montre des valeurs que le moteur ne prend pas, ne lit aucun fichier, n'enregistre rien : deux vérités (DEC-072, REG-4) |
| Écrire le fichier à chaque valeur d'un geste | le plus simple ; l'éditeur étudié écrit à chaque changement | des dizaines d'écritures et de versions d'avant par geste, `persist.backups_kept` vidé de ses vraies versions ; rien de plus pour la personne |
| Tout en séance, avec un bouton « Enregistrer » (ou Appliquer) | aucune écriture involontaire | contraire à `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` A1.2 F et à la logique de l'éditeur étudié (§17.11) ; une valeur perdue à la fermeture surprend |
| La source la plus forte admise par défaut (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` A1.2 E (1) : séance d'abord) | tout réglage se change, sans question de cible | presque tout irait en séance et serait perdu à la fermeture : la question du mainteneur (« comment on le save ») resterait sans réponse ; remplacée par la cible (demande D, §13.5) |
| Global dans la couche du joueur (un second fichier du joueur, commun à tous les projets) | la source existe ; aucune constante du registre ne bouge | elle est au-dessus du projet : une valeur globale battrait le projet, contre la hiérarchie choisie (« Default > global > projet ») ; et un jeu livré lit cette couche |
| Global comme la part la plus basse de la couche du projet | aucune source neuve | la couche du projet refuse `editor.*` (T-EDI-6), or les préférences de l'éditeur sont le premier usage de Global ; et ce qui est rangé « projet » se cuit dans le jeu livré, alors que Global ne doit jamais y entrer |
| Nommer la source `global` dans le code et les commandes, comme le mot affiché | le mot du mainteneur, partout le même | `global` nomme déjà une portée du même registre (`scope = global`, `x-t3dd-scope`) : un schéma dirait deux choses sous un mot ; le mot affiché reste « Global », le code dit `all_projects` (§3.4bis) |
| Faire attendre L1 au pas 1b (aucune allocation par envoi dès le premier jour) | aucun écart d'allocation, même déclaré | le pas 1b attend un amendement de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, design validé : toute la suite des réglages et le pas 3 derrière elle attendraient ; l'écart est borné (au plus une allocation par réponse revenue, hors des images), déclaré et fermé au pas 1b, comme celui de la caméra (§6) |
| Global comme une part du défaut (des « défauts du poste ») | aucune source neuve | « la valeur déclarée est celle qui tourne » (CL-31) ne serait plus vraie ; la provenance ne distinguerait plus le code d'un fichier de la personne |
| Deux fenêtres, « Réglages du projet » et « Préférences », comme l'éditeur étudié | sa logique sépare les deux | l'apparence est celle du web, une fenêtre à pages (DEC-081) ; la séparation se garde par les deux familles de pages et la cible visible ; tranché par le mainteneur (une fenêtre à pages comme le web, §13.4) |
| Une interface de réglages écrite par chaque module | chaque module saurait au mieux se montrer | des centaines de panneaux à écrire et à tenir ; contraire à REG-9 et à DEC-265 ; la demande du mainteneur |
| Cacher les réglages d'un module éteint, comme le web | moins de lignes | `reglages.md` §3.2 : un module éteint a ses réglages et ils s'écrivent ; on prépare un module avant de l'allumer |
| Lire le registre directement depuis la fenêtre (une référence partagée) | une réponse sans attendre un lot | un verrou ou une copie de plus ; ce qu'un agent voit différerait de la fenêtre |
| Relire les valeurs à chaque image | toujours à jour | travail quand rien ne change (D16) ; les sujets `setting.changed` disent exactement quoi relire |
| Surveiller les fichiers sur le disque | un changement à la main se verrait seul | c'est P4 (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §1) ; un contrôle à la reprise de la fenêtre suffit, sans fil ni réveil |
| Des réglages par objet (une clé par maillage, par sonde) | une seule fenêtre pour tout | les clés d'un réglage sont connues au démarrage ; un objet a sa place dans la scène, avec l'annulation (§3.7) |
| Un interrupteur « réglages avancés » qui cache des lignes | moins de lignes au premier regard | « tous les réglages en temps réel » ; la recherche et les filtres trouvent sans rien cacher |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-5, la fenêtre au repos | fenêtre ouverte 60 s sans entrée : images demandées, appels envoyés, réveils | `the_open_settings_window_at_rest_asks_no_image_and_no_call` (L1) | 0 image, 0 appel |
| C-2, zéro allocation | dessiner la fenêtre déjà vue ; une réponse scalaire appliquée à sa ligne ; une valeur envoyée pendant un geste | essais d'allocation existants ; `a_value_answered_updates_its_line_without_allocating` (L1) ; `a_settings_drag_allocates_nothing_per_value` (L1 ou pas 1b d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, le second fusionné) | 0 |
| C-10, aucune image perdue | la mire `editor-cadence` en plein écran, fenêtre Réglages ouverte, un curseur tiré 10 s | `bench/editeur-reglages`, scénario « glisser sous la mire » | aucun écart entre deux images au-delà de 1,5 période |
| délai d'effet | entre la valeur affichée par le curseur et la valeur prise par l'hôte (`setting.changed`) | `bench/editeur-reglages`, scénario « glisser » | p50 et p99 publiés ; p99 sous une période de l'écran proposé, à confirmer par la mesure |
| une écriture par geste | glisser 2 s, puis relâcher : écritures du fichier et versions d'avant | `a_drag_writes_the_project_file_once_with_one_previous_version` (L2) | 1 écriture, 1 version d'avant |
| ouverture | temps de la première page affichée et de toutes les pages, pour 1 000 et 10 000 réglages (un module d'essai qui en déclare autant) | `bench/editeur-reglages`, scénario « ouverture » | publié ; aucune image de l'éditeur allongée pendant l'ouverture |
| l'outillage dans l'éditeur (décision intégrée 6, brouillon ; construction `dev-tools` ; après L3c) | le temps du premier appel d'une commande fédérée après un changement de `xtask` (il le recompile), machine au calme puis chargée ; le p50 et le p99 d'un appel chaud ; la plus longue liste d'attente du transport sous une rafale d'un agent | `bench/editeur-reglages`, scénarios « outillage, premier appel » et « outillage, appel » | publiés dans le résultat du banc et sa fiche ; fixent `editor.dev_tools.call_wait_ms` (p99 du premier appel, avec sa marge) et `editor.dev_tools.queue_capacity` ; disent si le départ de `cargo` à chaque appel domine (décision intégrée 6, point 4) |
| C-8, couverture de commande | chaque geste de la fenêtre est un appel nommé ; aucune commande propre à la fenêtre pour un réglage | garde `the_settings_window_calls_only_setting_commands` (L1) ; parité du pas 3 | 100 % |
| C-9, couverture des réglages | chaque réglage a un défaut, des bornes et une description (C-9 inchangé) ; un réglage sans titre est compté et publié par `setting.coverage.check` (avertissement, jamais un échec) | `setting.coverage.check` | 100 % pour C-9 ; le nombre sans titre publié, visé à zéro après L4b |
| module au choix (DEC-101) | module d'essai absent, éteint, allumé | `a_module_declares_its_settings_and_the_window_shows_them_without_editor_code` (L4) | absent : aucune ligne ; éteint : page et bandeau, écriture faite avec `setting.module_off` ; allumé : page |

Toute mesure de cadence se fait en plein écran, à la définition de l'écran, machine au calme, sa charge
écrite avec le chiffre (DEC-285). Le banc `bench/editeur-reglages` est écrit par un agent de mesures après
L2 ; sa fiche dit la machine, la commande et le commit.

## 13. Écarts, risques, questions ouvertes

[004-editeur-reglages-ecarts-risques-et-questions.md](004-editeur-reglages-ecarts-risques-et-questions.md)

## 14. Découpage en lots

[005-editeur-reglages-decoupage-en-lots.md](005-editeur-reglages-decoupage-en-lots.md)

## 15. Décisions intégrées

Chaque ancien amendement est écrit dans la partie qui porte maintenant sa règle ; il n'existe plus de fichier d'amendement. Le numéro garde le renvoi de l'ancien texte (« décision intégrée N »).

| N° | Sujet | Partie |
|---|---|---|
| 1 | hôte du moteur : deux trous de la façade, une dépendance | 006-editeur-reglages-hote-du-moteur.md ; l'ordre de L1 : 005-editeur-reglages-decoupage-en-lots.md |
| 2 | lien de la fenêtre, lignes d'exemple, réglages de l'hôte (L1) | 006-editeur-reglages-hote-du-moteur.md |
| 3 | pièces des lignes de réglage (L2b) | 007-editeur-reglages-lignes-cible-et-provenance.md |
| 4 | cible d'écriture et en-tête à quatre puces (L2) | 007-editeur-reglages-lignes-cible-et-provenance.md |
| 5 | titre, marque de niveau et provenance d'une ligne (L3) | 007-editeur-reglages-lignes-cible-et-provenance.md |
| 6 | page « Développement » des outils du dépôt (DEC-315) | 008-editeur-reglages-page-developpement.md |

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-11
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-12-11 (« Validé, on code (Recommandé) ») (DEC-312) ; lignes écrites à sa demande par l'agent qui conduit, comme pour `editeur.md` (DEC-289).
