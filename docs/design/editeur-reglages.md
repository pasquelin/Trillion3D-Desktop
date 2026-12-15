# Design — Régler le moteur depuis l'éditeur

| | |
|---|---|
| **Chantier** | P3b (la partie « réglages du moteur » de l'éditeur ; ses lots partent après l'entrée de l'éditeur dans `develop`, `editeur.md` §14.1, lot E2) |
| **Statut** | **VALIDÉ** le 2026-12-11 par le mainteneur (DEC-312) |
| **Validation par le mainteneur** | **Réponse du mainteneur au questionnaire du 2026-12-03** : « Je valide (Recommandé) » ; et pour la demande A (le niveau « Global ») : « Oui, ajoute-le (Recommandé) » (à écrire dans `reglages.md` par un architecte). Le bloc « Validation » du §16 reste à remplir par lui (règle : un agent ne l'écrit jamais). |
| **Date** | 2026-12-03 ; accordé le même jour avec `editeur.md` après sa conformité (`.claude/worktrees/comptes-rendus/conformite/editeur-reglages-conformite-2026-12-03.md` : 8 majeurs, 6 mineurs, tous versés) |
| **Specs d'entrée** | `docs/specs/editeur.md` (§14 : EX-5, EX-6, EX-24, EX-25, Q-12 ; §16 ; §17.2 ; §17.11 ; §18.1) ; `docs/specs/pilotage-et-automatisation.md` (EX-7, EX-21, EX-23, EX-24, INV-11, CL-28, CL-33, AUT-F19, AUT-F28, par `reglages.md` §2) ; `docs/regles/09-tout-pilotable.md` ; `docs/regles/10-tout-reglable.md` (REG-4, REG-7, REG-9, REG-14) |
| **Études et références** | `docs/references/trillion3d-interface.md` (§4.12, §7.6, §7.6bis) ; les écarts voulus au web (`.claude/worktrees/comptes-rendus/interface/ecarts-voulus-au-web.md`, hors de git) |
| **Décisions qui l'encadrent** | DEC-063, DEC-072, DEC-080, DEC-101, DEC-131, DEC-145, DEC-236, DEC-264, DEC-265, DEC-266, DEC-275, DEC-277, DEC-285 ; la demande du mainteneur du 2026-12-03 (ci-dessous) ; DEC-315 point 7 (la page « Développement », amendement 6, brouillon) |
| **Crates concernées** | `t3dd_editor` (la fenêtre Réglages, son lien à l'hôte du moteur) ; aucune crate neuve par ce design ; rien de neuf dans `t3dd_settings` sans les deux demandes d'amendement du §13.5 ; par l'amendement 6 (brouillon), la feature `dev-tools` de `t3dd_editor`, et, chacune par son design, `t3dd_settings` (demande O), `t3dd_command` (demande P), la crate que `core.md` choisira pour `project.*` et `t3dd_project` (demande S), la crate du transport par processus enfant que `core.md` crée (demande T ; l'éditeur la lie, avec l'option `federation` de `t3dd_command`, dès qu'il fédère l'outil `t3dd`, à partir du lot de la fenêtre des modules, `commandes.md` §3.2.2, livré compris ; `dev-tools` ne gouverne que le fournisseur `dev`, la page et la recherche du dépôt) et l'outillage `xtask` (demandes Q et T) |
| **Designs dont celui-ci dépend** | validés : `reglages.md` (amendements jusqu'au 25), `commandes.md`, `core.md`, `scene.md` ; en brouillon : `editeur.md` (l'éditeur tel qu'il est, ses pas du §14.2), `mires.md` amendement 1 (le calibreur, A1.2 E et F) |
| **Code d'où il part** | `examples/p2-apercu/src/engine_settings.rs`, `config.rs`, `sample_data.rs`, `command.rs`, `session.rs`, branche `apercu/relecture`, tête `e018a112` (lus le 2026-12-03) ; `crates/t3dd_settings`, `crates/t3dd_engine` sur `develop` (`2e51dc7b`) |

**La demande du mainteneur** (2026-12-03, ses mots) : « faire la partie reglage du moteur dans leditor, pour
ne pas a avoir a tout faire d'un coup, il doit y en avoir enormement deja, il faut une partie dédier, je veux
savoir comment ca fonctionne il y a un fichier de config par projet ? un fichier par defaut ? en gros comment
on regle le moteur ? et comment on le save. et comment on fait des modif de reglage pour tel ou tel projet ?
[…] il y a quoi comme bonne pratique optimiser, performante et robuste sur ce sujet ? ». Plus tôt, confirmé
par lui : l'éditeur modifie **tous** les réglages du moteur **en temps réel** (règles 09 et 10, REG-7) ; les
mires servent à en voir l'effet (`mires.md` amendement 1). Puis, transmis par l'agent qui conduit : « il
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

Le texte de ce design est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [03-01-3-architecture.md](editeur-reglages/03-01-3-architecture.md) | 361 | 3. Architecture … 3.11 Table des chemins (DEC-142, DEC-148) |
| [09-01-9-surface-de-commande.md](editeur-reglages/09-01-9-surface-de-commande.md) | 92 | 9. Surface de commande … Dans l'éditeur |
| [amendements/README.md](editeur-reglages/amendements/README.md) | 375 | amendements 1-6 : un fichier par amendement, une ligne chacun dans cet index (8 fichiers) |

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
   préférence de l'éditeur **en global** (vos choix). Comme l'éditeur étudié (`docs/specs/editeur.md`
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
`reglages.md`, une septième source, qui change une promesse d'un design validé). Vos quatre questions sont
tranchées (§13.4).

## 1. Objectifs et non-objectifs

**Objectifs.**

- Dire ce que la fenêtre Réglages de l'éditeur fait déjà face au système des réglages, vérifié dans le
  code (§3.1).
- Faire de la fenêtre un client complet du registre (`reglages.md`) : tout réglage déclaré se lit et se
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
| Le registre, ses sources, ses fichiers, ses commandes | `reglages.md` (validé) : ce design n'en est qu'un client ; deux demandes d'amendement au §13.5 |
| Les réglages propres à l'éditeur (`editor.*`, `controls.look.*`) : leur liste et leurs défauts | `editeur.md` §9, déclarés aux lots E1 et E2 (DEC-236), la disposition au pas 5 (`editeur-disposition`) ; ils apparaissent ici d'eux-mêmes par §3.6 |
| Appliquer chaque valeur aussitôt, Annuler et OK au pied de la fenêtre | `mires.md` amendement 1, A1.2 F, lot `calibreur` temps 0 (`editeur.md` §14.2, pas 7) : ce design le reprend sans le refaire |
| Envoyer les valeurs aux mires qui tournent dans leur propre programme | `mires.md` A1.2 E (2) et (3) ; ce design ne change que E (1), A1.4 et la part « fichiers » du temps 1 du calibreur, par demande (§13.5, demande D) |
| Les niveaux de rendu eux-mêmes (leurs noms, leurs groupes, leurs valeurs) | `niveaux-de-rendu.md` (P3) ; la page « Niveaux » du lot L8 les montre par les commandes de profils |
| L'inspecteur des objets (panneau Détails) | `editeur.md` pas 11 (P3b) et T-EDI-5 ; ce design n'en fixe que la frontière (§3.7) |
| La surveillance des fichiers sur le disque | P4 (`io-et-streaming.md`), comme le dit `reglages.md` §1 ; ici, un contrôle quand la fenêtre reprend la main (§3.8) |

**En quoi la fenêtre fait mieux qu'Unreal.**

| Ce que la fenêtre fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Chaque ligne dit son niveau** (Défaut, Global, Projet ; et plateforme, scène, joueur, essai, niveau choisi quand ils la donnent), ce qui la masque et ce qui reviendrait ; une valeur écrite sous une source plus forte le dit **avant** d'être écrite | AUT-F19, AUT-F28 (priorités à trous, provenance illisible) ; CL-28 (le refus par priorité ne va qu'au journal) | essais `an_all_projects_value_under_a_project_value_says_so_before`, `each_line_names_the_source_that_gives_its_value` (L2, L3) |
| **Une valeur qui attend un rechargement montre les deux valeurs** (celle qui tourne, celle qui attend) et la cible ; l'éditeur étudié signale seulement « redémarrage nécessaire » (§17.11) et le perd au redémarrage | CL-33 ; `docs/specs/editeur.md` §17.11 | essai `a_value_waiting_for_a_reload_shows_both_values_and_its_target` (L3) |
| **Un geste écrit le fichier une fois**, hors des images, sa version d'avant gardée ; l'effet se voit pendant le geste | §17.11 (écrit à chaque changement) | essai `a_drag_writes_the_project_file_once_with_one_previous_version` ; banc `bench/editeur-reglages`, scénario « glisser » (§12) |
| **Toute action de la fenêtre est une commande `setting.*`**, la même au terminal, par MCP, par UTCP ; aucune n'existe que par la fenêtre | EDT-F12 ; §16 de la spec (« pas de commande à chaud » pour la taille de l'historique) | parité des surfaces (C-8, T-PIL-3) ; garde `the_settings_window_calls_only_setting_commands` (L1) |
| **Aucune ligne d'interface écrite par un module** : ses pages viennent de ses déclarations | REG-9 ; EDT-F28 (valeurs figées sans réglage) | essai du module d'essai `a_module_declares_its_settings_and_the_window_shows_them_without_editor_code` ; garde `no_source_of_the_settings_window_names_a_domain` (L4) |

**C-10 et C-11.** La fenêtre ne dessine pas l'image du monde. Sa part de C-10 : **ne rien coûter aux
images**, fenêtre fermée ou ouverte au repos (aucune image demandée, aucun appel), et pendant un geste au
plus une écriture de séance par lot de service de l'hôte, jamais une écriture de fichier ; la mire
`editor-cadence` (`mires.md` §3.5, jouée dans l'éditeur au seul pas 3b d'`editeur.md`) jouée fenêtre ouverte, curseur tiré, ne doit montrer aucun écart d'image
au-delà de 1,5 période. Sa part de C-11 : laisser régler **toute** valeur qui touche l'image, en direct, à
côté de son effet (le calibreur, `mires.md` amendement 1) ; elle n'abaisse aucune valeur d'elle-même.

## 2. Exigences reprises des specs

| Exigence | Source | Prise en compte |
|----------|--------|-----------------|
| EX-5 toute action est une commande | `editeur.md` (spec) §14 | §9 : la fenêtre n'appelle que `setting.*`, `scene.setting.*`, `backup.*`, `module.*`, `confirmation.*` ; les deux commandes `editor.setting.*` d'aujourd'hui disparaissent (L1) |
| EX-6 l'état se lit par commande (« réglages ») | spec §14 | §9 : `setting.list`, `setting.get`, `setting.source.list`, `setting.pending.list` ; la cible choisie de la fenêtre est le réglage `editor.settings.save_target`, lu par `setting.get` |
| EX-24 rien en dur | spec §17.9 | §9 « Réglages » : un réglage neuf, le reste repris de `reglages.md` ; aucune liste de domaines écrite dans l'éditeur (§3.6) |
| EX-25 ouvrir un réglage par commande | spec §17.9 | `editor.settings.open {name?}` ouvre la fenêtre sur la ligne nommée ; la commande reçoit tous ses arguments (`page?`, `search?`, `name?`) au pas 2 d'`editeur.md`, une seule extension (§9) |
| Q-12 persistance des réglages d'éditeur | spec §14 | en **Global** (choix du mainteneur) : le fichier Global, hors de tout projet (source `all_projects`, demande A, §13.5) ; changée pour un projet seul : le fichier du joueur de ce projet, hors du projet, jamais le projet versionné (T-EDI-6, §3.4bis) |
| §17.11 pas d'Appliquer ; « redémarrage nécessaire » signalé | spec §17.11 | §3.4 (écrit aussitôt, `mires.md` A1.2 F) ; §3.5 (mieux : les deux valeurs et la cible) |
| EX-7 sources hiérarchisées, tracées, retirables | `pilotage-et-automatisation.md` | §3.5 : la source de chaque ligne, retirer une source par ligne |
| EX-21 provenance, valeur qui reviendrait, refus expliqué | idem | §3.5 : `setting.source.list` en bulle et en volet |
| EX-23 choix de l'utilisateur distingué, retirable, enregistrable | idem | §3.4 : la cible « Global » pour les choix de l'auteur, la couche du joueur pour ceux du joueur (§3.4bis) ; retirer par ligne, en un clic |
| EX-24 (pilotage) liste, bornes, unité, attente de rechargement, schéma pour les formulaires | idem | §3.6 : formulaires tirés de `setting.get_schema` ; demande B (§13.5) pour les titres et catégories |
| REG-4 même registre pour fichier, ligne de commande, commande, éditeur | règle 10 | §3.2 : la copie privée disparaît ; une seule source de vérité (DEC-072) |
| REG-7 à chaud par défaut ; rechargement et build déclarés avec la raison | règle 10 | §3.4, §3.5 : effet aussitôt ; rechargement montré et proposé ; build lu, avec sa raison |
| REG-9 l'éditeur tire ses formulaires du schéma | règle 10 | §3.6 |
| REG-14 jamais sans effet en silence | règle 10 | §3.4 : l'essai à blanc nomme la source qui masquerait, avant l'écriture |
| « Dans l'éditeur » de `reglages.md` §9 : formulaires du schéma, validation par essai à blanc, source gagnante et accès à la provenance, masqué ou ramené par une limite montré, attente de rechargement dite | `reglages.md` | §3.4, §3.5, §3.6 : chacun de ces points a son lot (L2, L3, L4) |

**Questions de la spec.** Q-12 : ci-dessus. Les autres questions de `docs/specs/editeur.md` ne touchent
pas la fenêtre Réglages ; `editeur.md` (le design) y répond.

## 3. Architecture
[03-01-3-architecture.md](editeur-reglages/03-01-3-architecture.md)
### 3.1 Ce qui existe, vérifié dans le code (tête `e018a112` de `apercu/relecture`)
[03-01-3-architecture.md](editeur-reglages/03-01-3-architecture.md)
### 3.2 La fenêtre, client de l'hôte du moteur
[03-01-3-architecture.md](editeur-reglages/03-01-3-architecture.md)
### 3.3 La valeur changée : aussitôt, puis gardée une fois
[03-01-3-architecture.md](editeur-reglages/03-01-3-architecture.md)
### 3.4 Où une valeur est gardée : la hiérarchie et la cible
[03-01-3-architecture.md](editeur-reglages/03-01-3-architecture.md)
### 3.4bis Global et la couche du joueur : deux choses différentes
[03-01-3-architecture.md](editeur-reglages/03-01-3-architecture.md)
### 3.5 Chaque ligne est lisible et dit d'où vient sa valeur
[03-01-3-architecture.md](editeur-reglages/03-01-3-architecture.md)
### 3.6 Les pages : tirées des déclarations, sans code par module
[03-01-3-architecture.md](editeur-reglages/03-01-3-architecture.md)
### 3.7 Réglage du moteur ou propriété d'un objet : la frontière
[03-01-3-architecture.md](editeur-reglages/03-01-3-architecture.md)
### 3.8 Les bonnes pratiques retenues
[03-01-3-architecture.md](editeur-reglages/03-01-3-architecture.md)
### 3.9 Module au choix ou socle (DEC-101)
[03-01-3-architecture.md](editeur-reglages/03-01-3-architecture.md)
### 3.10 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)
[03-01-3-architecture.md](editeur-reglages/03-01-3-architecture.md)
### 3.11 Table des chemins (DEC-142, DEC-148)
[03-01-3-architecture.md](editeur-reglages/03-01-3-architecture.md)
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
| boucle de service de l'hôte (tâche de réglages S1, commandes, modules S3) | le fil de l'hôte, nommé, créé par l'éditeur à son démarrage (L1) avant que l'ordonnanceur de l'hôte n'existe : un fil dédié listé (§3.2), le seul que ce design ajoute, retiré quand la demande H à `core.md` est tenue | à chaque appel, réponse de travail ou échéance ; il dort au repos (`docs/help/en/commands-and-automation/settings-host.md`, « What it costs ») |
| écriture des fichiers | tâches de fond de l'ordonnanceur de l'hôte (`persist`) | après la pose dans la source |
| la fenêtre : lignes, contrôles, dessin | le fil principal de l'éditeur | à un événement ; le dessin, seulement quand une ligne change |
| la boucle de l'éditeur, réveillée par une réponse | le fil principal | quand la file de sortie de la source de la fenêtre reçoit une réponse ou un sujet |

Aucun point de synchronisation sur le chemin d'une image : la fenêtre envoie et lit des messages. La vue 3D
de l'éditeur, quand elle lira des réglages (pas 10 d'`editeur.md`), les lira dans les copies publiées de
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
  et l'enveloppe est réemployée par le registre (`editeur.md` pas 1b, et l'amendement de `commandes.md`
  qu'il attend : l'enveloppe, la boîte des arguments et celle de la réponse rendues à la source et
  réemployées ; la copie JSON des arguments écrite dans la réserve du journal de la séance). **D'ici le pas
  1b**, chaque envoi alloue (`Registry::call` fait un `Box<Envelope>`, `gate.rs` l. 660 ; la copie JSON
  des arguments, l. 883 à 899 ; la boîte de la réponse, l. 902), au plus une fois par réponse revenue
  (une seule valeur en vol par ligne) : écart déclaré (§13.1), comme celui de la caméra d'`editeur.md`.
  L1 ne l'attend pas : sinon toute la suite des réglages, et le pas 3 derrière elle, attendraient un
  amendement d'un design validé. L'essai `a_settings_drag_allocates_nothing_per_value` entre avec celui
  des deux lots, L1 ou le pas 1b, qui est fusionné le second.
- Quand rien ne change : aucun appel, aucune réponse, aucune image.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | non | sans objet : la fenêtre ne tient aucune donnée de jeu ; ses lignes sont des valeurs simples, sans `Rc` ni `Arc` | revue |
| D2 | oui | la fenêtre ne fait pas attendre le fil principal : chaque appel rend aussitôt, la réponse revient plus tard ; l'hôte sert sur son propre fil | essai `the_window_never_waits_for_an_answer` (L1) : un hôte qui répond en 200 ms n'allonge aucune image de l'éditeur |
| D3 | non | sans objet : aucune simulation ni rendu ici | — |
| D4 | oui | aucune allocation par image ; une réponse scalaire n'alloue rien ; un envoi pendant un geste n'alloue rien dès le pas 1b d'`editeur.md` (d'ici là, au plus une allocation par réponse revenue, écart déclaré, §6) | `a_value_answered_updates_its_line_without_allocating` (L1) ; `a_settings_drag_allocates_nothing_per_value` (L1 ou pas 1b, le second fusionné) |
| D5 | oui | les formulaires viennent du schéma construit une fois au gel ; les textes de la réflexion seulement là où l'éditeur les lit (option `descriptions`) | essai du module d'essai (L4) |
| D6 | non | sans objet | — |
| D7 | non | sans objet | — |
| D8 | non | sans objet | — |
| D9 | non | sans objet | — |
| D10 | oui | changer un réglage ne demande ni compilation ni relance (sauf un réglage de build, dit) ; un rechargement de module se fait d'un bouton | essai `a_value_waiting_for_a_reload_shows_both_values_and_its_target` (L3) |
| D11 | oui | une mire qui plante ne touche pas la fenêtre (elle tourne dans son programme, `mires.md` A1.2 D) ; un hôte qui refuse de démarrer laisse l'éditeur ouvert, la fenêtre disant pourquoi | essai `a_host_that_cannot_start_leaves_the_window_saying_why` (L1) |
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
| `T-REG-2` niveaux de rendu | MUST | plus tard (L8, après `niveaux-de-rendu.md`) | la page « Niveaux » par `setting.selector.list`, `setting.profile.*` | conçu sans être mesuré |
| `T-REG-3` couverture des réglages en CI | MUST | oui | C-9 inchangé (défaut, bornes, description) ; un réglage sans titre est compté et publié par `setting.coverage.check` (avertissement, jamais un échec ; demande B), visé à zéro après L4b | mesuré ici |
| `T-REG-4` schéma écrit dans le projet | SHOULD | oui (inchangé) | la fenêtre écrit par les commandes qui gardent la ligne `#:schema` | mesuré ici |
| `T-REG-5` lecture d'un réglage sans coût | MUST | sans objet ici | la fenêtre ne lit pas dans un système chaud | — |
| `T-PIL-1` registre de commandes unique | MUST | oui | la fenêtre n'emploie que des commandes `setting.*` | mesuré ici |
| `T-PIL-2` mode sans fenêtre | MUST | oui | tout ce que fait la fenêtre se fait sans elle, par les mêmes commandes | mesuré ici |
| `T-PIL-3` parité des surfaces | MUST | oui | aucune commande propre à la fenêtre pour un réglage | au pas 3 d'`editeur.md` |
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
| Réglages du projet écrits aussitôt dans le fichier de configuration par défaut du projet, à chaque changement ; certaines pages ne s'écrivent qu'au bouton « définir comme défaut » ; un fichier en lecture seule (gestion de versions) n'est pas écrit | documentation d'Epic « Project Settings » (https://dev.epicgames.com/documentation/unreal-engine/project-settings-in-unreal-engine, lue le 2026-12-03) ; « Configuration Files » (https://dev.epicgames.com/documentation/unreal-engine/configuration-files-in-unreal-engine) ; rapport UE-97273 (https://issues.unrealengine.com/issue/UE-97273) | aucun | oui, dépassé : une seule règle pour toutes les pages (aucune page à bouton), une écriture par geste au lieu d'une par changement, et un fichier qu'on ne peut pas écrire le dit sur la ligne (`command.conflict`, erreur de `persist`) | `a_drag_writes_the_project_file_once_with_one_previous_version` ; `a_project_file_that_cannot_be_written_says_so_on_the_line` (L2) |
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
| les fichiers qu'elle écrit (projet, plateformes) | gardés | leur conversion est à `export-web.md` (P8b), comme pour tout fichier de réglages |
| le fichier Global et le fichier du joueur de l'éditeur | perdus | ils ne quittent pas le poste ; Global n'entre jamais dans un jeu (§3.4bis) |

## 9. Surface de commande
[09-01-9-surface-de-commande.md](editeur-reglages/09-01-9-surface-de-commande.md)
### Réglages
[09-01-9-surface-de-commande.md](editeur-reglages/09-01-9-surface-de-commande.md)
### Dans l'éditeur
[09-01-9-surface-de-commande.md](editeur-reglages/09-01-9-surface-de-commande.md)
## 10. Stack et dépendances

Une dépendance neuve pour la crate, déjà dans son arbre : `serde_json` (amendement 1, point 3). La fenêtre emploie aussi ce que l'éditeur et le moteur ont déjà : `t3dd_engine` (la
façade, déjà une dépendance de l'éditeur pour ses ensembles), `t3dd_command`, `t3dd_settings`, `rfd` pour
les boîtes du système (déjà retenue par `editeur.md` §10).

| Besoin du moteur (et le chantier où il arrive) | Candidate retenue | Autre candidate | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------------|-----------------|-----------------------------------------------|
| un hôte du moteur dans l'éditeur (P3b) | la façade `t3dd_engine::start_declaring` (amendement 1, point 1 ; `core.md` amendement 63) | refaire le démarrage dans l'éditeur | la façade fait tout (faits, fichiers, déclarations des modules, gel, service) |
| lire le schéma JSON de `setting.get_schema` (P3b) | `serde_json` (amendement 1, point 3) | une forme typée de l'index, demandée à `reglages.md` | — |
| boîtes « exporter » et « importer » (P3b) | `rfd` (déjà là) | — | — |

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `serde_json` (amendement 1, point 3) | 1.0.154 (`[workspace.dependencies]`) | `preserve_order`, `float_roundtrip` (celles du workspace) | MIT OR Apache-2.0 | `foldhash`, `indexmap`, `itoa`, `memchr`, `serde`, `serde_core`, `zmij` (`Cargo.lock`) : permissives, déjà admises par `cargo deny` dans l'arbre du workspace (liste blanche de `deny.toml`) | retenue ; déjà dans l'arbre de l'éditeur par `t3dd_command` et `t3dd_reflect` |
| `process-wrap` (amendement 6, point 6 ; la crate du transport, demande T, sous Windows seulement) | `=11.1.0`, épinglé dans `[workspace.dependencies]` | `default-features = false`, `std`, `job-object`, `kill-on-drop` ; dépendance de la seule cible `cfg(windows)` | MIT OR Apache-2.0 | sous Windows : `windows` 0.101 et ses crates (`windows-core`, `windows-link`, `windows-result`, `windows-strings`, et deux macros procédurales, `windows-implement`, `windows-interface`), `indexmap` (déjà dans l'arbre) : MIT OR Apache-2.0 ; `nix`, tiré par `std` sous Unix seulement, n'entre pas (la crate ne prend `process-wrap` que sous Windows) | retenue ; le relecteur de la troisième conformité de l'amendement 6 a fait tourner `cargo deny` dans un projet d'essai jetable, avec le `deny.toml` du dépôt, en tirant `process-wrap` 11.1.0 (`std`, `job-object`, `kill-on-drop`) sous Windows : `bans ok, licenses ok, sources ok`, puis a effacé le projet et le cache ; téléchargement soumis à l'accord du mainteneur (condition de départ de L3c) ; coût de construction (D5) au point 14 |
| `rustix`, option `process` (amendement 6, point 6 ; la crate du transport, sous Unix seulement) | la clé de l'espace de travail (1.1.6) | l'option `process` ajoutée dans la ligne de la crate (les options s'ajoutent à celles de la clé : `thread`, `std`, `time`) ; dépendance de la cible `cfg(unix)` | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | aucune crate de plus : l'option ne tire que du code de `rustix` | retenue ; déjà admise par `cargo deny` dans l'arbre |

### Frontières non Rust

Aucune. La fenêtre est du Rust sûr ; ce qui touche au système passe par `rfd` et `winit`, déjà retenus par
`editeur.md`.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Garder la copie privée du registre dans l'éditeur | elle existe, elle marche pour montrer | elle montre des valeurs que le moteur ne prend pas, ne lit aucun fichier, n'enregistre rien : deux vérités (DEC-072, REG-4) |
| Écrire le fichier à chaque valeur d'un geste | le plus simple ; l'éditeur étudié écrit à chaque changement | des dizaines d'écritures et de versions d'avant par geste, `persist.backups_kept` vidé de ses vraies versions ; rien de plus pour la personne |
| Tout en séance, avec un bouton « Enregistrer » (ou Appliquer) | aucune écriture involontaire | contraire à `mires.md` A1.2 F et à la logique de l'éditeur étudié (§17.11) ; une valeur perdue à la fermeture surprend |
| La source la plus forte admise par défaut (`mires.md` A1.2 E (1) : séance d'abord) | tout réglage se change, sans question de cible | presque tout irait en séance et serait perdu à la fermeture : la question du mainteneur (« comment on le save ») resterait sans réponse ; remplacée par la cible (demande D, §13.5) |
| Global dans la couche du joueur (un second fichier du joueur, commun à tous les projets) | la source existe ; aucune constante du registre ne bouge | elle est au-dessus du projet : une valeur globale battrait le projet, contre la hiérarchie choisie (« Default > global > projet ») ; et un jeu livré lit cette couche |
| Global comme la part la plus basse de la couche du projet | aucune source neuve | la couche du projet refuse `editor.*` (T-EDI-6), or les préférences de l'éditeur sont le premier usage de Global ; et ce qui est rangé « projet » se cuit dans le jeu livré, alors que Global ne doit jamais y entrer |
| Nommer la source `global` dans le code et les commandes, comme le mot affiché | le mot du mainteneur, partout le même | `global` nomme déjà une portée du même registre (`scope = global`, `x-t3dd-scope`) : un schéma dirait deux choses sous un mot ; le mot affiché reste « Global », le code dit `all_projects` (§3.4bis) |
| Faire attendre L1 au pas 1b (aucune allocation par envoi dès le premier jour) | aucun écart d'allocation, même déclaré | le pas 1b attend un amendement de `commandes.md`, design validé : toute la suite des réglages et le pas 3 derrière elle attendraient ; l'écart est borné (au plus une allocation par réponse revenue, hors des images), déclaré et fermé au pas 1b, comme celui de la caméra (§6) |
| Global comme une part du défaut (des « défauts du poste ») | aucune source neuve | « la valeur déclarée est celle qui tourne » (CL-31) ne serait plus vraie ; la provenance ne distinguerait plus le code d'un fichier de la personne |
| Deux fenêtres, « Réglages du projet » et « Préférences », comme l'éditeur étudié | sa logique sépare les deux | l'apparence est celle du web, une fenêtre à pages (DEC-081) ; la séparation se garde par les deux familles de pages et la cible visible ; tranché par le mainteneur (une fenêtre à pages comme le web, §13.4) |
| Une interface de réglages écrite par chaque module | chaque module saurait au mieux se montrer | des centaines de panneaux à écrire et à tenir ; contraire à REG-9 et à DEC-265 ; la demande du mainteneur |
| Cacher les réglages d'un module éteint, comme le web | moins de lignes | `reglages.md` §3.2 : un module éteint a ses réglages et ils s'écrivent ; on prépare un module avant de l'allumer |
| Lire le registre directement depuis la fenêtre (une référence partagée) | une réponse sans attendre un lot | un verrou ou une copie de plus ; ce qu'un agent voit différerait de la fenêtre |
| Relire les valeurs à chaque image | toujours à jour | travail quand rien ne change (D16) ; les sujets `setting.changed` disent exactement quoi relire |
| Surveiller les fichiers sur le disque | un changement à la main se verrait seul | c'est P4 (`reglages.md` §1) ; un contrôle à la reprise de la fenêtre suffit, sans fil ni réveil |
| Des réglages par objet (une clé par maillage, par sonde) | une seule fenêtre pour tout | les clés d'un réglage sont connues au démarrage ; un objet a sa place dans la scène, avec l'annulation (§3.7) |
| Un interrupteur « réglages avancés » qui cache des lignes | moins de lignes au premier regard | « tous les réglages en temps réel » ; la recherche et les filtres trouvent sans rien cacher |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-5, la fenêtre au repos | fenêtre ouverte 60 s sans entrée : images demandées, appels envoyés, réveils | `the_open_settings_window_at_rest_asks_no_image_and_no_call` (L1) | 0 image, 0 appel |
| C-2, zéro allocation | dessiner la fenêtre déjà vue ; une réponse scalaire appliquée à sa ligne ; une valeur envoyée pendant un geste | essais d'allocation existants ; `a_value_answered_updates_its_line_without_allocating` (L1) ; `a_settings_drag_allocates_nothing_per_value` (L1 ou pas 1b d'`editeur.md`, le second fusionné) | 0 |
| C-10, aucune image perdue | la mire `editor-cadence` en plein écran, fenêtre Réglages ouverte, un curseur tiré 10 s | `bench/editeur-reglages`, scénario « glisser sous la mire » | aucun écart entre deux images au-delà de 1,5 période |
| délai d'effet | entre la valeur affichée par le curseur et la valeur prise par l'hôte (`setting.changed`) | `bench/editeur-reglages`, scénario « glisser » | p50 et p99 publiés ; p99 sous une période de l'écran proposé, à confirmer par la mesure |
| une écriture par geste | glisser 2 s, puis relâcher : écritures du fichier et versions d'avant | `a_drag_writes_the_project_file_once_with_one_previous_version` (L2) | 1 écriture, 1 version d'avant |
| ouverture | temps de la première page affichée et de toutes les pages, pour 1 000 et 10 000 réglages (un module d'essai qui en déclare autant) | `bench/editeur-reglages`, scénario « ouverture » | publié ; aucune image de l'éditeur allongée pendant l'ouverture |
| l'outillage dans l'éditeur (amendement 6, brouillon ; construction `dev-tools` ; après L3c) | le temps du premier appel d'une commande fédérée après un changement de `xtask` (il le recompile), machine au calme puis chargée ; le p50 et le p99 d'un appel chaud ; la plus longue liste d'attente du transport sous une rafale d'un agent | `bench/editeur-reglages`, scénarios « outillage, premier appel » et « outillage, appel » | publiés dans le résultat du banc et sa fiche ; fixent `editor.dev_tools.call_wait_ms` (p99 du premier appel, avec sa marge) et `editor.dev_tools.queue_capacity` ; disent si le départ de `cargo` à chaque appel domine (amendement 6, point 4) |
| C-8, couverture de commande | chaque geste de la fenêtre est un appel nommé ; aucune commande propre à la fenêtre pour un réglage | garde `the_settings_window_calls_only_setting_commands` (L1) ; parité du pas 3 | 100 % |
| C-9, couverture des réglages | chaque réglage a un défaut, des bornes et une description (C-9 inchangé) ; un réglage sans titre est compté et publié par `setting.coverage.check` (avertissement, jamais un échec) | `setting.coverage.check` | 100 % pour C-9 ; le nombre sans titre publié, visé à zéro après L4b |
| module au choix (DEC-101) | module d'essai absent, éteint, allumé | `a_module_declares_its_settings_and_the_window_shows_them_without_editor_code` (L4) | absent : aucune ligne ; éteint : page et bandeau, écriture faite avec `setting.module_off` ; allumé : page |

Toute mesure de cadence se fait en plein écran, à la définition de l'écran, machine au calme, sa charge
écrite avec le chiffre (DEC-285). Le banc `bench/editeur-reglages` est écrit par un agent de mesures après
L2 ; sa fiche dit la machine, la commande et le commit.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

| Écart | Règle | Se ferme au |
|-------|-------|-------------|
| la fenêtre lit une copie privée qui ne prend aucun fichier, et ses valeurs ne font rien | REG-4, DEC-072 | L1 |
| le choix « Projet / Cette scène » ne change pas où l'on écrit, et sa bulle le promet | REG-14 | L2 (et L7 pour la scène) |
| la bulle d'une ligne de compilation dit « fixé par les fichiers du projet » | REG-7 | L3 |
| les pages rangent les domaines par une liste écrite à la main | EX-24, REG-9 | L4 |
| les titres sont les noms techniques, en anglais ; aucun réglage du dépôt ne déclare de titre | REG-9 | L3 (la ligne les montre), L4b (les titres écrits), avec les demandes B et G (§13.4, question 3 tranchée) |
| les commandes `setting.*` de l'éditeur n'atteignent pas encore le terminal ni MCP | règle 09 | pas 3 d'`editeur.md` |
| entre L1 et le pas 3, deux registres de commandes dans le processus (celui de l'éditeur pour `editor.*`, celui de l'hôte pour `setting.*`), aucun ouvert au dehors | T-PIL-1, DEC-072 | pas 3 d'`editeur.md` (demande C tenue) |
| un envoi pendant un geste alloue (l'enveloppe, la copie JSON, la réponse), au plus une fois par réponse revenue | D4, C-2 | pas 1b d'`editeur.md` (§6) |
| le fil de l'hôte est créé par l'éditeur, hors de l'ordonnanceur (listé, §3.2) | règle 07, « Concurrence » | demande H à `core.md` tenue |

### 13.2 Ce qui n'est pas mesuré

Le délai d'effet, le coût d'ouverture et le comportement sous la mire : rien n'est encore écrit. Rien sous
Windows ni Linux (l'éditeur ne tourne que sous macOS).

### 13.3 Risques, et ce qui les lève

| Risque | Ce qui le lève |
|--------|----------------|
| l'hôte du moteur dans l'éditeur se dispute la fenêtre ou le fil principal (macOS veut l'interface sur le fil principal) | la boucle de service sur un fil à elle, le serveur de l'hôte étant le pont de l'éditeur ; essai `a_host_that_cannot_start_leaves_the_window_saying_why` et l'auto-essai en fenêtre |
| deux registres de commandes dans un processus (celui de l'éditeur, celui de l'hôte) brouillent la parité | demande C (§13.5), accordée par `editeur.md` : le pas 3 ne part qu'elle tenue, y fait entrer `editor.*` dans le registre de l'hôte et ouvre le lien de l'hôte, son critère étant « `editor.*` et `setting.*` atteints par le même lien » ; d'ici là, aucun des deux n'est ouvert au dehors |
| le registre de l'hôte n'accepte pas une piste servie par un autre fil que sa boucle de service (la session de l'éditeur, sur le fil de la fenêtre) | `[à vérifier au départ du lot de la demande C]` ; la demande C le nomme ; à défaut, l'éditeur passe ses commandes par la file de son pont et les applique à sa frontière, sans second registre |
| le pas 1b tarde (il attend un amendement de `commandes.md`) | L1 ne l'attend pas ; l'allocation par envoi est bornée et déclarée (§6, §13.1) |
| la réponse d'un appel arrive tard sur un hôte chargé (une page de 10 000 lignes) | les pages s'affichent au fil des réponses ; banc « ouverture » ; un seul appel en vol par ligne |
| un fichier du projet tenu en lecture seule par un outil de versions | `persist` refuse, la ligne le dit, la valeur reste en séance (rien n'est perdu) |
| le mainteneur veut une autre cible par défaut | un seul réglage (`editor.settings.save_target`) |

### 13.4 Questions pour le mainteneur : tranchées le 2026-12-03

Les quatre questions du brouillon sont fermées par les choix du mainteneur (ses mots en tête du design) :

| Question | Sa réponse | Où elle est versée |
|----------|------------|--------------------|
| 1. Où va une valeur changée, sans rien choisir ? | « **Dans ce projet** » pour un réglage du moteur ou d'un module | §3.4 ; défaut `auto` de `editor.settings.save_target` |
| 2. Les préférences de l'éditeur (thème, langue, disposition, raccourcis) : tous les projets ou par projet ? | « **En global** », un projet pouvant en changer une pour lui ; la hiérarchie « Default > global > projet » | §3.4, §3.4bis ; demande A |
| 3. Les noms des réglages | lisibles, « avec une description », traduits | §3.5 ; demandes B et G |
| 4. Une fenêtre ou deux ? | une fenêtre à pages, comme le web, « en utilisant les components de forms » | §3.5, §3.6 |

Plus aucune question ne reste ouverte dans ce design. Un point à dire au mainteneur, sans question : une
préférence d'éditeur changée « pour ce projet » reste chez la personne (le fichier du joueur de ce projet,
hors du projet), parce que T-EDI-6 (MUST) interdit qu'une disposition, des raccourcis ou une échelle entrent
dans le projet versionné ; s'il voulait une préférence imposée à toute l'équipe d'un projet, ce serait un
changement de T-EDI-6, à décider par lui.

### 13.5 Ce que ce design demande aux autres designs

Écrit comme demandes ; aucun design validé n'est modifié ici. `editeur.md`, brouillon comme celui-ci, a été
accordé le même jour : sa part des demandes C, E et H y est versée (son §5, son §9, son §13.5, son §14.2).

| Design | Demande |
|--------|---------|
| `reglages.md` (**demande A**, rendue nécessaire par le choix du mainteneur « Default > global > projet » ; **à valider par le mainteneur** : elle change une promesse d'un design validé, « six sources ») | **une source neuve, affichée « Global », nommée `all_projects` dans le code et les commandes** (`global` nomme déjà une portée, §3.4bis), au rang 2, entre le défaut déclaré et le projet : la hiérarchie devient défaut < Global (`all_projects`) < projet < plateforme < scène < utilisateur (le joueur) < séance. (1) **Ce qu'elle est** : les choix d'un auteur pour tous ses projets, sur son poste ; un fichier TOML de l'auteur, `<dossier de configuration de l'utilisateur>/t3dd/all-projects.toml` (racine logique `user:`), lu et édité comme les fichiers de l'auteur (`toml_edit`, commentaires et ordre gardés, une clé par ligne, version d'avant gardée) ; son chemin est le réglage `setting.all_projects_file` (dérivé de `os.user_config_dir`, vide = pas de source Global, marqué `admin` comme `setting.user_file`, puisqu'il décide d'où viennent des valeurs) ; dans le code, `Source::AllProjects`. (2) **Où elle existe** : dans un hôte de développement seulement (éditeur, outil, jeu lancé par l'outil, programmes des mires) ; derrière `setting.author_files` ; **jamais lue par un jeu livré, jamais cuite dans sa table** (`reglages.md` §3.11). (3) **Ce qu'elle admet** : la déclaration ajoute `all_projects` à ses sources ; règle par défaut de la macro : un réglage qui admet `project`, et la famille `editor.*` et `controls.look.*` (qui n'admettent pas `project`), l'admettent ; **un réglage `simulation` ne l'admet jamais** (deux auteurs d'une même partie verraient deux mondes ; `setting.source_not_allowed`), ni un réglage de compilation. (4) **Commandes** : `setting.all_projects.set`, `setting.all_projects.clear` (classe `persist`, essai à blanc, retour `backup.restore`, comme `setting.project.*`) ; `setting.save {to: all_projects}` ; `setting.source.list` et `position` nomment `all_projects` avec son fichier et sa ligne ; `setting.export` le montre ; le filtre `@source:all_projects`. (5) **Pourquoi ni dans la couche du joueur ni dans celle du projet** : la couche du joueur est au-dessus du projet, contre la hiérarchie choisie, et un jeu livré la lit ; la couche du projet est partagée et versionnée, et refuse `editor.*` (§3.4bis). (6) **Ce que touche cette constante** : le nombre et l'ordre des sources (`reglages.md` §9, « Constantes gardées en dur ») ; l'insertion sous le projet ne change le sens d'aucun fichier existant, puisque l'ordre relatif des six sources reste le même ; les douze positions de §3.4 en deviennent quatorze (`all_projects` : directes, puis profils choisis). (7) **Essais demandés** : `all_projects_is_under_project_and_over_default`, `all_projects_never_read_by_a_shipped_game`, `simulation_setting_refuses_all_projects`, `all_projects_file_keeps_comments`, `a_project_value_beats_the_all_projects_one`. |
| `reglages.md` (**demande B**) | §3.14 : le schéma porte, pour chaque réglage, son **titre**, sa **catégorie**, son **ordre** et son **indice d'affichage** (les textes de la réflexion, `editor(title, category, order, display)`), et pour chaque ensemble son titre, dans la forme `index` ; `setting.coverage.check` compte et publie un réglage sans titre (avertissement, jamais un échec : C-9 ne change pas). La réflexion a la place de ces textes (`FieldTexts::title`, `category`, `order`, `display`) ; aucun réglage n'en déclare aujourd'hui : chaque crate qui déclare des réglages ajoute leurs titres et catégories, par une demande à son design (lots listés au §14, ligne L4b) |
| `core.md` (**demande C**, accordée par `editeur.md`, qui la porte aussi à son §13.5) | un seul registre de commandes par processus, celui de la façade : (1) `HostLaunch` prend les ensembles de commandes du programme (un champ, comme `sets` pour les réglages), et les commandes `editor.*` s'y inscrivent ; (2) le programme y a sa piste, dont il appelle lui-même la frontière sur son fil (l'éditeur : la session, sur le fil de sa fenêtre), la boucle de service de l'hôte servant le reste ; (3) le lien de l'hôte sert l'une et l'autre : un appel du terminal, de MCP ou d'UTCP atteint `editor.*` et `setting.*` par le même lien. `[à vérifier au départ de son lot : que le registre accepte une piste servie par un autre fil que la boucle de service]`. Jusque-là, l'éditeur garde son registre pour `editor.*`, la fenêtre appelle celui de l'hôte pour `setting.*`, et aucun des deux n'est ouvert au dehors ; le pas 3 d'`editeur.md` part la demande tenue |
| `mires.md` amendement 1 (**demande D**) | A1.2 E (1) : la fenêtre écrit dans la **cible choisie** (§3.4 de ce design), pendant le geste par la séance, à la fin par `setting.save` ; E (2) et E (3) inchangés, l'éditeur envoyant aux enfants `setting.file.reload {path}` puis `setting.clear {names}` quand une valeur passe de la séance au fichier. **A1.4 et la part « écriture des fichiers » du temps 1 passent à L1 et L2 de ce design** : le temps 1 ne garde que l'enfant `p2-image-d-essai`, sa relance et son image ; ses essais `the_settings_window_shows_every_set_its_modules_declare` et `every_setting_but_a_build_one_is_written_by_the_window` deviennent ceux de L1 et L2. A1.2 I et la table des commandes : `preview.setting.clear` devient `setting.clear` et la commande de la cible (L1 retire les deux commandes de l'éditeur). Le temps 0 n'écrit aucun fichier (la séance de la copie privée, comme aujourd'hui) ; le temps 1 part après L1 (`editeur.md` §14.2) |
| `editeur.md` (**demande E**, versée le 2026-12-03) | §9 : `editor.setting.set` et `editor.setting.clear` retirées au lot L1, la fenêtre n'appelant plus que `setting.*` dans la cible choisie ; §14.2 : les lots de ce design ont leur place dans la file unique de l'éditeur, calibreur compris |
| `application-native.md`, à écrire en P7 (**demande F**) | la préparation d'un jeu livré liste les réglages dont la valeur effective, dans l'hôte de développement de la personne qui prépare, vient de la source Global (`all_projects`) : le jeu livré ne les aura pas ; elle propose de les mettre dans le projet (`setting.project.set`) ou de partir sans eux |
| `interface-de-jeu.md` (**demande G**) | le titre court et la phrase d'un réglage ont des clés de message tirées de son nom (par exemple `setting.<nom>.title`, `setting.<nom>.help`), le texte anglais de la déclaration servant de source ; un module livre leurs traductions dans ses fichiers de messages (§3.8 de ce design-là) ; l'éditeur les lit par `t3dd_ui_text`, sans table de mots par module dans `t3dd_editor` ; d'ici là, le titre anglais du code |
| `reglages.md` (**demande I**, amendement 3 de ce design ; la note de `presentation.md` 17.14 la rend nécessaire) | §3.14 : la déclaration d'un réglage peut nommer **sa note** : le nom d'une commande d'état de son module et le sujet qui la fait relire ; le schéma les porte (`x-t3dd-note: {status, topic}`). La commande rend `{sentence, action: {words, calls: [{name, args}]}}` ou rien. Sans note déclarée, rien ne change *[Note d'un amendement validé par l'agent qui conduit le 2026-12-13 (DEC-233), le texte validé ci-dessus inchangé : `reglages.md` amendement 60 tient cette demande — l'attribut `note(status = …, topic = …)` (texte ou constante), `SettingDecl::note`, `x-t3dd-note` dans les deux formes du schéma, la vérification au lancement (commande et sujet présents, du module du réglage, commande `observe` sans argument qui répond un `SettingNote`), refus `setting.note_invalid` rendu par `engine.declaration_refused` ; la réponse `SettingNote { sentence: NoteText, action: Option<NoteAction { words: NoteText, calls: Vec<NoteCall { name, args }> }> }`, la phrase et les mots du bouton étant une clé de message et ses arguments (`NoteText { key, args }`) que la fenêtre traduit, chaque texte classé (`key` `trusted`, les valeurs des arguments et les appels `untrusted`), une clé vide valant « rien », `args` étant le texte d'un objet JSON, chaque appel converti par la fenêtre en `BatchStep` et joué par `command.run_batch` ; une note d'un réglage d'un programme exige ses commandes et son sujet au registre de l'hôte (`ProgramCommands`, demande C), tenue par `editeur-lien` (pas 3 d'`editeur.md`) ; lot `reglages-note-au-schema`.]* |
| `reglages.md` (**demande K**, amendement 4 de ce design, brouillon) | le plan de l'essai à blanc d'une écriture d'un fichier (`setting.project.set`, `setting.all_projects.set`) porte le masque en forme typée (un champ `masked_by` : le code `setting.masked`, la position qui masque et sa valeur) ; `setting.save {to: user}` rend les états relus comme les autres écritures ; `Cleared`, `setting.save` et `setting.get` portent une version ; un enregistrement se conditionne à une version (`if_version`) ; d'ici là, la fenêtre lit la ligne du plan qui commence par `MASKED_PLAN` (exportée par le registre) et relit la ligne par `setting.get` |
| `reglages.md` (**demande L**, amendement 5 de ce design, brouillon) | l'état d'un réglage (`SettingState`, dans `setting.get`, `setting.source.list` et les réponses des écritures) nomme l'origine de sa limite (`limit_origin` : le fichier de plateforme et sa ligne, ou le fait de la machine lu), pour que la ligne dise « la limite et son origine » (§3.5) ; d'ici là, elle dit la valeur demandée, la valeur prise et la limite |
| `reglages.md` (**demande M**, amendement 5 de ce design, brouillon) | la position d'une valeur donnée par un niveau de qualité porte son sélecteur et sa source en forme typée (`profile: {selector, source}` dans `SettingState` et dans une ligne de `setting.source.list`), pour que la fenêtre ne lise plus la phrase anglaise « profile chosen by <sélecteur> in the <source> » (`Given::selector`) |
| `editeur.md` (**demande N**, amendement 5 de ce design, brouillon) | §3.5, la liste des composants : `SliderField`, un curseur et le champ de son nombre, comme l'amendement 17 l'a fait pour `ActionLine` ; une valeur glissée et tapée exactement, une seule `NumberSpec` (bornes, pas compté d'un départ donné, décimales, unité) |
| `core.md` et `editeur.md` (**demande H**) | `editeur.md` (versée) : son §5 liste le fil de l'hôte, et le critère de son pas 8 se lit « hors du journal et du fil de l'hôte du moteur (`editeur-reglages.md` §3.2) ». `core.md` : une forme de la façade qui ouvre la boucle de service sur un fil dédié de son propre ordonnanceur et rend la main à l'appelant ; elle tenue, l'éditeur ne crée plus ce fil |
| `reglages.md` (**demande O**, amendement 6 de ce design, brouillon ; lot `reglages-reponses-publiques`) | **une seule fonction publique par réponse, sur un registre gelé, que les commandes de l'hôte appellent aussi** : la page de `setting.list` (sa taille passée en argument), la provenance de `setting.source.list`, le plan d'une écriture d'un fichier de l'auteur ; `observe::list` et `observe::source_list` n'emploient du service que son registre. Et **une fonction neuve**, `write_author_values` : plusieurs valeurs posées ou retirées dans un fichier de l'auteur, en une écriture, commentaires et ordre gardés, que **l'hôte prend aussi** pour l'étape « fichier » de `setting.save {to: project}`, `setting.project.set` et `.clear` (`commands/edit.rs`). `SettingsCatalog::freeze(…).schema()` est déjà public. Fichiers : `crates/t3dd_settings/src/commands/observe.rs`, `commands/edit.rs`, `commands/mod.rs`, `file/author.rs` et leurs essais. Raison : `xtask` (demande Q) répond ce que répond l'hôte, par les mêmes fonctions *[Note d'un amendement brouillon, le texte validé ci-dessus inchangé : `reglages.md` amendement 52, point 8 — le travail de l'hôte prend les trois pas de `write_author_values` (lecture bornée, `author_values_text`, écriture en un lot par `JobCtx::replace_files`), pas la fonction elle-même, qui prend un `PersistCtx` ; la seule règle neuve, le texte, n'existe qu'une fois, et un essai prouve les mêmes octets.]* |
| `commandes.md` (**demande P**, amendement 6 de ce design, brouillon ; lots `commandes-outillage-appel` pour (1) et (2), `commandes-federation` pour (3) à (5)) | (1) **déplacer** de `xtask/src/commands/mod.rs` vers `t3dd_command`, à côté de `DEV_DOMAIN`, ce qui existe : `TOOL_ALIAS`, `CALL_ENTRY`, `ARGS_OPTION`, `ARG_OPTION`, et la lecture d'une enveloppe écrite par un autre processus, `result_field` et `error_message` ; `xtask` les lit de là. (2) **Neuf** : le point d'entrée `call` prend l'essai à blanc comme option de l'appel (`--dry-run`, sa constante avec les autres, que l'outil `t3dd` prend aussi) ; la requête porte `dry_run` et la commande répond par sa fonction `#[plan]`, comme dans un hôte ; quelles commandes en ont une se déduit de leur classe, déjà dans le catalogue (aucun champ neuf, `t3dd.catalog.v1` inchangé). (3) **La fédération dans `t3dd_command`, sous une option `federation` éteinte par défaut**, prise par `t3dd_cli` et par l'éditeur ; un essai prouve qu'un jeu livré n'en a rien (`a_shipped_game_holds_nothing_of_the_federation`). Un programme déclare un fournisseur externe et son transport ; l'inscription, après le gel, des commandes lues dans son catalogue, en une nouvelle génération ; chaque commande fédérée est un travail de fond de la fédération, quelle que soit sa classe : la porte le crée, `job.status` le suit, la réponse va à la source de l'appelant ; **`job.cancel`** passe au transport par sa voie des arrêts : un appel pas encore parti est sauté (`cancelled`, rien fait), un appel en vol voit son arbre arrêté (`cancelled`, avec `written: unknown` pour une commande `persist`, l'appelant relisant). Les codes rendus par un transport : `command.busy` (existant ; le fournisseur dans `details`), `command.provider_timed_out` et `command.provider_failed` (neufs ; leur sens et leur orthographe : amendement 6, point 4). **`commandes-L6` possède `crates/t3dd_cli/**`** : la fédération n'est donc pas écrite dans son lot mais dans `commandes-federation`, que `commandes-L6` prend ensuite pour fédérer `xtask` dans l'outil `t3dd`. (4) **Trois commandes neuves** du domaine `command` : `command.provider.enable {provider}` (`control` : le transport relit ses réglages, la fédération lit le catalogue du fournisseur, inscrit ses commandes, rend la liste ; rejouée, elle relit), `command.provider.disable {provider}` (`control` : retire ses commandes en une nouvelle génération, arrête son transport ; retour : `command.provider.enable`), `command.provider.list` (`observe` : chaque fournisseur, son état, sa génération, sa dernière erreur). (5) **Amender §3.7.1** (« le travail tourne sur l'ordonnanceur du moteur, jamais sur un thread à lui ») : une exception pour le transport d'un fournisseur externe, qui attend un processus enfant sur un fil à lui ; raison : un processus enfant attendu (des minutes pour un `cargo` qui construit) ne doit pas tenir une place de service de l'ordonnanceur, qui sert les commandes de l'hôte. Fichiers de `commandes-federation` : `crates/t3dd_command/src/federation.rs` (neuf), l'option du `Cargo.toml` de la crate, les codes, les trois commandes et la ligne qui inscrit la fédération au registre (leurs fichiers à fixer par l'amendement de `commandes.md`) ; **sans dépendance** (le catalogue porte déjà le nom et la classe de chaque commande, `CatalogCommand`) |
| `workspace.md` (**demande Q**, amendement 6 de ce design, brouillon ; lot `outils-reglages-dev`, après `commandes-outillage-appel`, qui touche le même `xtask/src/commands/mod.rs`, et après `reglages-reponses-publiques`) | §15.12 : six commandes de l'outillage, domaine `dev`, sur le registre que `xtask` résout déjà (`settings::resolve`, le dépôt pour projet, aucune séance), aux formes de l'hôte (amendement 6, point 7) : `dev.setting.describe` (`observe` ; forme de `setting.get_schema {format: index}`), `dev.setting.list {cursor?, limit?}` (`observe` ; `setting.list`), `dev.setting.source.list {name}` (`observe` ; `setting.source.list`), `dev.setting.set {name, value}` et `dev.setting.clear {names}` (`persist` ; `setting.project.set` et `.clear`, l'essai à blanc par leur `#[plan]`), `dev.setting.save {values}` (`persist` ; plusieurs valeurs en une écriture, l'écart du point 7). Toutes par les fonctions de la demande O ; le fichier `settings/project.toml` du dépôt, fait s'il manque, copie gardée par `replace_file`. Destructrice : non, copie gardée et fichier versionné. Fichiers : `xtask/src/commands/settings.rs` (neuf), la ligne d'inscription dans `xtask/src/commands/mod.rs`, la table du manuel de l'outillage ; essais `dev_setting_list_answers_what_a_call_without_arguments_takes`, `dev_setting_describe_covers_every_set_of_the_tooling` (« tout réglage paraît dans l'éditeur »), `dev_setting_answers_are_the_forms_of_the_host`, `dev_setting_save_writes_the_file_once_and_keeps_its_comments`, `dev_setting_set_dry_run_plans_and_writes_nothing`, `dev_setting_set_refused_writes_nothing`, `dev_setting_set_never_writes_all_projects` *[Note d'un amendement brouillon, le texte validé ci-dessus inchangé : `workspace.md` amendement 45 tient cette demande — les six commandes aux formes et par les fonctions de l'hôte ; le registre de l'outil prend le stockage natif, la racine du dépôt et une réserve de copies à lui sous le dossier de données de la personne ; `xtask` prend l'option `descriptions` de `t3dd_reflect` ; trois commandes de plus, `dev.setting.schema.generate` (la directive de schéma du point 9 tenue) et `dev.setting.backup.list` et `.restore` (les copies lues et remises par commande, sur les fonctions de `backup.*`) ; trois demandes, à `core.md` (la lecture des dossiers de la personne, la crate choisie par `core.md`), à `reglages.md` (son amendement 54 : `schema_answer`, les listes de codes publiques) et à `commandes.md` (les fonctions de `backup.list` et `.restore` publiques) ; le lot attend aussi `lot/P1-audit-macros` et `lot/doublons-31-aides-essai-2`, qui tiennent de ses fichiers.]* |
| `editeur.md` (**demande R**, amendement 6 de ce design, brouillon) | (1) §14.2 : L3c **juste après L3, ou juste après L3b une fois l'amendement 5 versé, et avant L4b**. (2) §5 et le critère du pas 8 : les fils `provider-transport` et `provider-wait` de la crate du transport (demande T ; amendement 6, points 4 et 6), présents dans tout éditeur qui fédère, livré compris, sont listés avec le journal et le fil de l'hôte. (3) La fédération de l'outil `t3dd` par l'éditeur (`commandes.md` §3.2.2) passe par `commandes-federation` et la même crate du transport, jamais un second transport *[Note d'un amendement brouillon, le texte validé ci-dessus inchangé : `core.md` amendement 74, point 10 — un troisième fil de la crate du transport, `provider-read` (la sortie d'erreur lue au fil de l'appel), se liste au point (2) avec `provider-transport` et `provider-wait`.]* *[Note d'un amendement brouillon, le texte validé ci-dessus inchangé : `editeur.md` amendement 20 tient cette demande — L3b puis L3c entre L3 et L4b dans la file ; les trois fils du transport au §5 et au critère du pas 8 ; ce que L3c déclare et lie (six `editor.dev_tools.*` bornés par les constantes de la crate du transport, `t3dd_project_settings` et les six lignes `project.*` retirées de `LEFT_OUT`, l'option `federation` de la façade) ; une demande à `commandes.md` : `Registry::wake_service` publique, pour le réveil du fournisseur dans un hôte que la façade porte.]* |
| `core.md` (**demande S**, amendement 6 de ce design, brouillon ; lot `core-reglages-projet-lies`) | l'ensemble `project.cargo_settings` (et avec lui les autres ensembles `project.*` de `t3dd_project`, la demande (1) d'`editeur.md` §13.5 qu'elle précise) déclaré dans **une crate légère qu'un hôte lie, au choix de `core.md`**, et lu de là par `t3dd_project` ; l'éditeur le porte alors dans son hôte, et `LEFT_OUT` perd ses lignes `project.*`. Fichiers : à fixer par l'amendement de `core.md`. Raison : le transport de l'outillage relit `project.cargo.program` (`admin`) à l'hôte, comme l'outil `t3dd` le lit chez lui |
| `core.md` (**demande T**, amendement 6 de ce design, brouillon ; lot `core-transport-par-processus`) | **une crate neuve, d'outillage : le transport d'un fournisseur de commandes par processus enfant**, que prennent l'outil `t3dd` (`commandes-L6`, pour fédérer `xtask`), l'éditeur (dès qu'il fédère l'outil `t3dd`, livré compris) et `xtask` (son attente), et que ne lie aucun jeu livré. Elle tient **tout le transport**, une seule fois : le lancement d'un appel (la description du lancement donnée par le programme, relue à chaque naissance du fil et à chaque `command.provider.enable`), ses sorties dans deux fichiers du dossier temporaire du système et leur nettoyage, la liste d'attente bornée, les deux voies (appels, arrêts), l'échéance, les codes (`command.busy`, `command.provider_timed_out`, `command.provider_failed` et la fin bornée de la sortie d'erreur), la lecture de l'enveloppe (par `t3dd_command`, demande P (1)), l'interface de transport de la fédération (demande P (3)) ; **l'arbre de processus** : un groupe à l'enfant (Unix, `process_group(0)`) ou un objet de tâche (Windows, `process-wrap`) ; **l'attente sans récolte** : sous Unix `rustix::process::waitid` avec `EXITED` et `NOWAIT`, une fin comptée seulement si `exited`, `killed` ou `dumped` (macOS répondant aussi pour un enfant gelé ; un gel venu du dehors : une pause déclarée, puis l'attente reprise), sous Windows l'attente du chef par la bibliothèque standard (`inner_mut().wait()`), **jamais le `wait` de la tâche entière**, qui sonde toutes les 100 ms (`RECHECK_INTERVAL`) ; **le dernier signal** après la fin du chef, et **l'arrêt** : `SIGKILL` au groupe avant la récolte, ou `JobObjectHandle::terminate` ; puis la récolte, le groupe oublié ou la copie de la poignée de la tâche rendue. Les réglages (échéance, capacité, pause d'un gel, longueur de la fin d'erreur) sont donnés par le programme qui la prend, l'échéance sous une borne de la crate, `LONGEST_CALL_WAIT` (une heure, `Fixed (bound)`), qu'aucun programme ne dépasse et que le nettoyage du dossier temporaire emploie (`editor.dev_tools.*` pour l'éditeur, les siens pour l'outil `t3dd`). **L'attente vit aujourd'hui sur la branche `lot/outils-arret-par-heure-de-depart`** (`xtask/src/build_time/builder.rs`, `wait_for_the_end_holding_the_number`, `workspace.md` amendement 43), pas encore fusionnée, hors de `crates/`, que le moteur ne peut pas lier [4. m2]. **Pourquoi une crate neuve** : une crate du socle refuse les fils (T-NON-64) et `std::process` et entre dans les jeux livrés ; `t3dd_platform` entre aussi dans les jeux livrés ; `t3dd_project` n'est lié par aucun hôte. Sa couche et son nom : à fixer par `core.md` (`tools/crates.tsv`). Dépendances : `t3dd_command` (option `federation`), `rustix` (clé de l'espace de travail, option `process`) sous Unix, `process-wrap = "=11.1.0"` sous Windows (§10) ; aucun `unsafe`. Fichiers : `crates/<nom>/Cargo.toml`, `crates/<nom>/src/lib.rs`, et trois modules, `tree.rs` avec `tree/unix.rs` et `tree/windows.rs` (groupe, tâche, dernier signal, récolte), `wait.rs` avec `wait/unix.rs` et `wait/windows.rs` (l'attente du chef sans récolte et la pause d'un gel), `transport.rs` (le fil, les deux voies, la liste, l'échéance, les sorties, les codes, l'enveloppe), avec leurs essais (amendement 6, point 6) ; sa ligne de `tools/crates.tsv`, `docs/architecture/crates.md` régénéré, les membres du `Cargo.toml` racine, la clé `process-wrap` de `[workspace.dependencies]`. Après `commandes-outillage-appel`, `commandes-federation` et `outils-arret-par-heure-de-depart` ; puis `outils-attente-commune` (par un amendement de `workspace.md`, fichier `xtask/src/build_time/builder.rs`) fait passer `xtask` sur son attente : une seule écriture *[Note d'un amendement brouillon, le texte validé ci-dessus inchangé : `core.md` amendement 74 tient cette demande, grandie par `commandes.md` amendement 87 — la crate `t3dd_process_transport` (option `provider`, allumée par défaut ; sans elle, la seule attente sans récolte, que `xtask` prend) ; un fournisseur se fait par `provider_declaration(name, domains, launch, wake)`, une seule liste de domaines ; `LaunchSource` est lue à deux rythmes : `describe` (programme, dossier, capacité, longueur d'une ligne) à chaque naissance du fil et à chaque `command.provider.enable`, `call_settings` (échéance, fin gardée, pause d'un gel) à chaque appel et à chaque pause ; la sortie d'erreur passe par un tube lu par un troisième fil, `provider-read` (fichier `stream.rs`, avec `stream/unix.rs` et `stream/windows.rs`), et un appel n'a plus qu'un fichier ; les bornes des réglages du transport sont publiées par la crate.]* |

## 14. Découpage en lots

Les lots vivent dans `crates/t3dd_editor/src/`, sauf L2b (dans `t3dd_controls`), L4b (dans les crates qui
déclarent des réglages) et L10 (le banc). Ils partent **après l'entrée de l'éditeur dans `develop`**
(`editeur.md` §14.1, E2). Chaque essai est nommé avec **la faute qu'il attrape**.

**Place dans l'ordre de départ d'`editeur.md` §14.2** (la file unique de l'éditeur, qui fait foi ; un lot à
la fois, DEC-266) : L1 part après le pas 2 et le temps 0 du calibreur, **avant son temps 1** ; puis viennent
le pas 3 (le lien, qui fait entrer `editor.*` dans le registre de l'hôte) et le pas 3b ; puis L2, L2b, L3 et
L4b ; puis les pas 4, 5 et 6 ; puis L4 à L9 ; L10 dès L2 et le pas 3b. Un temps du calibreur qui touche
`config.rs`, `engine_settings.rs` ou `command.rs` attend la fusion du lot de ce design en cours. L2, L2b, L3
et L4b passent devant les pas 4 à 6 parce que le mainteneur a demandé des réglages lisibles, rangés Défaut <
Global < Projet et enregistrés (ses choix du 2026-12-03), et parce que le pas 5 écrit la disposition par la
cible que L2 pose.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| **L1 `reglages-hote`** | l'éditeur ouvre l'hôte du moteur sur le projet ouvert (§3.2), sur le fil de l'hôte qu'il crée (listé), et l'arrête à sa fermeture ; l'hôte porte les ensembles de chaque crate et module que l'éditeur lie (la règle de `mires.md` A1.4, par la demande D) ; `engine_settings.rs` devient le client des commandes (`setting.get_schema`, `setting.list`, `setting.set`, `setting.clear`) ; abonnement aux sujets ; `editor.setting.set` et `.clear` retirés | `engine_host.rs` (neuf), `engine_settings.rs`, le branchement dans `config.rs`, `session.rs` (le champ), les deux commandes dans `command.rs`, le démarrage dans `main.rs` | E2 ; le pas 2 d'`editeur.md` (les noms) ; le temps 0 du `calibreur` | essais verts ; contrôle complet ; relecture complète ; conformité |
| | **Essais et leur faute** : `the_window_reads_the_value_of_the_project_file` (la copie privée qui ignore les fichiers) ; `a_value_set_in_the_window_is_the_value_the_host_runs` (deux registres de réglages) ; `the_settings_window_shows_every_set_its_modules_declare` (un ensemble de `gpu`, d'`input` ou de `link` oublié ; repris du temps 1 du calibreur) ; `an_agent_write_shows_in_the_open_window` (une fenêtre qui ne suit pas les autres écrivains) ; `the_open_settings_window_at_rest_asks_no_image_and_no_call` (un travail par image) ; `a_value_answered_updates_its_line_without_allocating` (une allocation par réponse) ; `a_settings_drag_allocates_nothing_per_value` (une allocation par valeur envoyée ; ici si le pas 1b est déjà fusionné, sinon au pas 1b) ; `the_window_never_waits_for_an_answer` (un appel bloquant sur le fil principal) ; `a_host_that_cannot_start_leaves_the_window_saying_why` (un éditeur qui tombe avec l'hôte) ; `the_editor_close_writes_the_waiting_player_file` (une valeur perdue à la fermeture) ; garde `the_settings_window_calls_only_setting_commands` (une écriture hors commande) | | | |
| **L2 `reglages-cible`** | la hiérarchie Défaut < Global < Projet et la cible « Global · Ce projet · Essai » (§3.4), le réglage `editor.settings.save_target`, la séance pendant le geste et `setting.save` à la fin (§3.3), l'essai à blanc et l'avertissement de masque, le retour en un clic au niveau du dessus, « Mettre dans le projet », « Mettre en global », « Retirer de… » ; l'écriture de chaque réglage dans un fichier (la part « fichiers » du temps 1 du calibreur, par la demande D) ; la cible « Global » n'apparaît qu'avec la demande A codée dans `t3dd_settings` (d'ici là, les préférences de l'éditeur vont au fichier du joueur de ce projet, et la ligne le dit) | `settings_target.rs` (neuf), le branchement dans `config.rs`, la déclaration du réglage avec ceux de l'éditeur | L1 ; pour « Global » : la demande A validée et son lot de `reglages.md` fusionné | idem ; un geste écrit une fois |
| | **Essais et leur faute** : `a_drag_writes_the_project_file_once_with_one_previous_version` (une écriture par valeur) ; `every_setting_but_a_build_one_is_written_by_the_window` (un réglage qui n'admet ni la séance ni l'utilisateur, laissé sans écriture ; repris du temps 1 du calibreur) ; `a_project_value_beats_the_all_projects_one` (une hiérarchie à l'envers) ; `an_all_projects_value_under_a_project_value_says_so_before` (un réglage sans effet en silence) ; `an_editor_preference_goes_to_all_projects_and_follows_every_project` (une préférence à refaire dans chaque projet) ; `an_editor_preference_for_one_project_never_enters_the_versioned_project` (T-EDI-6 rompue) ; `an_engine_setting_goes_to_this_project_without_choosing` (un défaut de cible autre que celui du mainteneur) ; `the_chosen_target_is_gone_when_the_window_closes` (un choix de cible qui survit à la fenêtre) ; `trial_values_are_gone_after_a_restart` (un essai qui fuit dans un fichier) ; `one_click_goes_back_to_the_level_below_and_says_which` (un retour qui saute un niveau ou ne dit pas lequel) ; `moving_an_all_projects_value_to_the_project_writes_two_files_each_with_its_previous_version` (une valeur globale qui reste aussi en Global, ou une version d'avant perdue) ; `a_value_changed_in_the_window_is_a_one_line_diff` (un fichier réécrit en entier ou réordonné) ; `a_project_file_changed_on_disk_is_never_overwritten` (le travail d'un coéquipier écrasé) ; `a_project_file_that_cannot_be_written_says_so_on_the_line` (un échec muet) ; `a_session_of_settings_replays_the_same_files` (un geste qui ne se rejoue pas) | | | |
| **L2b `composants-reglages`** (l'agent des composants) | les pièces de formulaire qui manquent (§3.5) : l'unité derrière un nombre et un curseur (`NumberSpec`, curseur) ; dans `SettingLine`, la place d'une marque de niveau après le nom, d'une seconde ligne en petit pour le nom technique et d'un glyphe (le cadenas) ; une étiquette qui ne se joue pas (dans `widgets/marks.rs`) ; dans la table des composants de `widgets.rs` ; **la note d'une ligne** (`presentation.md` 17.14), par la ligne qui agit, une avec l'alerte d'un raccourci (amendement 3) | `crates/t3dd_controls/src/widgets/{number.rs, slider.rs, setting.rs, marks.rs}`, la ligne de `widgets.rs` et leurs essais ; par l'amendement 3 : `widgets/{property.rs, chip.rs, test_kit.rs, tests.rs, composed_tests.rs, chart_tests.rs, web_tests.rs}` de `t3dd_controls`, `config.rs` et `app.rs` de `t3dd_editor` | E2 ; la place dans la file (`editeur.md` §14.2) | idem ; la garde des composants verte |
| | **Essais et leur faute** : `a_number_shows_its_unit_and_draws_again_without_allocating` (une unité dessinée par la fenêtre, ou une allocation par image ; renommé par l’amendement 5, le curseur n’ayant plus d’unité) ; `a_setting_line_places_its_level_mark_its_technical_name_and_its_glyph` (une ligne mise en page à la main) ; `a_tag_takes_no_event` (une étiquette qui se joue comme un filtre) ; `a_setting_line_places_its_note_and_its_button_under_its_help` (la note dessinée par la fenêtre ; le bouton de la note à la place du bouton de fin de ligne ; une allocation à chaque image) ; `a_note_drawn_or_played_lays_no_word_but_what_it_writes` (une note repliée à chaque événement, ou deux fois par dessin) ; `a_readout_keeps_its_value_within_its_row` (une lecture qui déborde sur la piste du curseur ; renommé par l’amendement 5) | | | |
| **L3 `reglages-provenance`** | la ligne lisible (nom traduit, phrase de description, nom technique en petit, contrôle de formulaire choisi par le type et l'indice d'affichage, unité), la marque de niveau, la provenance au survol, l'attente d'un rechargement et son bouton, la limite, le module éteint et « Allumer », la ligne de compilation et sa vraie raison, le cadenas `admin` (§3.5) ; le branchement des pièces de L2b (amendement 3 point 8) : les unités du schéma en mots de la langue, données à `NumberSpec::unit` (un champ de nombre, et le champ de la paire curseur et champ `SliderField`, aussi large que sa plus large valeur, amendement 3 point 9 ; plus de `SliderSpec::unit`, amendement 5), « Copier le nom » au menu de la ligne, `SettingWords` (nom technique, glyphe : le cadenas `Icon::Padlock`, marque de niveau par `Tag`, note par `ActionLine`) ; la note déclarée est le lot L3b (amendement 5) | `settings_origin.rs` (neuf), le branchement dans `config.rs`, les mots dans `labels.rs` | L2 ; L2b | idem |
| | **Essais et leur faute** : `each_line_names_the_source_that_gives_its_value` (une source invisible) ; `each_line_shows_its_description_under_its_name` (une aide cachée dans une bulle) ; `each_control_is_a_form_component_of_its_kind` (un champ dessiné à la main, un mauvais contrôle pour le type) ; `the_origin_lists_every_source_and_what_would_come_back` (une provenance partielle) ; `a_value_waiting_for_a_reload_shows_both_values_and_its_target` (un rechargement oublié) ; `a_build_setting_says_how_it_changes` (la bulle fausse d'aujourd'hui) ; `a_clamped_value_names_its_limit` (une valeur changée par la machine sans le dire) ; `an_admin_setting_is_marked` (un réglage de droits pris pour un autre) | | | |
| **L3b `reglages-note-declaree`** (amendement 5) | **la note déclarée** (§3.5, 17.14 (2)) : la fenêtre lit `x-t3dd-note` du schéma à l'ouverture, appelle la commande d'état qu'il nomme à l'ouverture puis à chaque événement du sujet qu'il nomme, montre la phrase et le bouton qu'elle rend, joue ses appels au bouton ; une ligne dont la note change de mots reçoit un nouveau `said::Said`, reposé *[Note d'un amendement validé par l'agent qui conduit le 2026-12-13 (DEC-233), le texte validé ci-dessus inchangé : `reglages.md` amendement 60, point 11 — ce que la fenêtre fait de la note déclarée. (1) **Lecture** : `x-t3dd-note` de la forme `index` du schéma, à l'ouverture et à chaque schéma neuf ; chaque ligne garde les deux noms. (2) **Abonnement, puis appels, dans cet ordre** : le lien s'abonne d'abord aux sujets distincts des notes, **puis** appelle chaque commande d'état distincte, avec `{}`, une fois ; ainsi un changement d'état entre les deux est vu, par l'événement ou par la réponse. Cet ordre vaut à l'ouverture et à chaque reprise de l'abonnement (un schéma neuf qui change les sujets : l'abonnement est rendu, repris, puis les commandes rappelées). Ensuite, **un appel par commande d'état distincte** à chaque passage où un événement de son sujet est arrivé (les événements d'un même passage réunis : un appel ; plusieurs lignes qui nomment une commande ne l'appellent qu'une fois). **Le second abonnement** (décision de l'agent qui conduit, DEC-090) : le lien garde un second numéro d'abonnement, pris par `Registry::subscribe` pour la source du lien, pour les sujets des notes ; l'abonnement de l'ouverture (`FOLLOWED_TOPICS`) reste tel quel ; jamais un réabonnement par union, qui perdrait des événements entre les deux. **Quand `subscribe` rend `None`** : aucune note déclarée sur la fenêtre (les commandes d'état ne sont pas appelées), une ligne au journal de la fenêtre, une seule fois par ouverture ou par reprise. (3) **Réponse** (`SettingNote`) : **la phrase et les mots du bouton sont, comme le titre et l'aide, une clé de message, le texte anglais source du module et ses arguments nommés** (`NoteText`). **Qui traduit** : dans `labels.rs` (lot L3b), la fonction `Label::of_key(key) -> Option<Label>` (la clé de texte → l'entrée de la table, dont `text(language)` donne le texte de la langue), puis le remplissage par nom par `t3dd_settings::fill_note_text`, la seule fonction de remplissage par nom (une seule écriture, DEC-072 : `labels.rs` l'appelle, il ne la récrit pas) ; **chaque clé de l'éditeur est une constante, écrite une fois dans `labels.rs`, que lisent le module de commandes (`command.rs`, qui construit les `NoteText`) et la table (`labels.rs`)** ; plus tard, la demande G (`t3dd_ui_text`) pour les clés des modules. **Quand ses tables ont la clé**, la ligne montre sa traduction remplie ; **sinon, le texte anglais rempli** (`english`), et une ligne au journal par clé inconnue, une fois par ouverture. Une clé vide, ou une erreur de la commande (module éteint, `command.unavailable`…, une ligne au journal une fois par commande et par code) : la ligne n'a pas de note déclarée. (4) **Une seule note par ligne** (`ActionLine`), par ordre : la note de la fenêtre, née d'un geste (amendement 4, point 5), puis la note de l'état du registre (attente d'un rechargement, limite, valeur masquée), puis la note déclarée ; le module éteint garde son bandeau. (5) **Le bouton** convertit chaque `NoteCall` en `BatchStep` (même `name`, même `args`) et les joue d'un seul `command.run_batch {steps, stop_on_error: true}` ; avant de jouer, la fenêtre lit la classe de chaque appel dans le registre de l'hôte (`find`, `decl`) et ne joue pas un appel de classe `destroy` ou `external`, ni marqué `admin` : « Pas joué : <nom> », à l'encre du danger, et au journal ; un lot refusé dit « Pas joué : <raison de l'hôte> » de même ; **les mots « Pas joué : … » viennent de la table des mots de l'éditeur (`labels.rs`)** ; après un lot joué, rien de plus : le sujet du module fait relire la note. (6) **Fichiers**, précisés : `settings_origin.rs`, le branchement dans `config.rs`, **et** `engine_settings.rs` (les appels, les événements, les réponses), `engine_host.rs` (le second abonnement), `labels.rs` (« Pas joué : … ») ; **après** `reglages-note-au-schema` (`reglages.md` amendement 60), `lot/doublons-39-noms` (il tient `config.rs`, `engine_host.rs`, `engine_settings.rs`), `lot/editeur-auto-essai-hors-livre` (il tient `config.rs` et `engine_host.rs`) et **`editeur-lien`** (le pas 3 d'`editeur.md`, qui tient `engine_host.rs`). (7) **Une note d'un réglage de l'éditeur** (`editor.*`, la première étant celle de `editor.language`, lot `editeur-langues-systeme` de `presentation.md` amendement 17, par sa commande `<préfixe du moment>.language.note`, aujourd'hui `editor.language.note`) exige que les ensembles de commandes de l'éditeur, commandes et sujets, soient inscrits au registre de l'hôte (`ProgramCommands::sets`, la demande C, tenue par **`editeur-lien`**, le pas 3 d'`editeur.md`) : aujourd'hui l'éditeur lance son hôte avec `ProgramCommands::NONE`, et une telle note ferait refuser son démarrage (`setting.note_invalid`, `reglages.md` amendement 60, point 6 bis). **Cette condition entre dans les « Fusionnés d'abord » d'`editeur-langues-systeme`** : `editeur-lien`, puis L3b. (8) **Essais**, dans `crates/t3dd_editor/src/settings_origin.rs` (son module d'essais) pour ceux de la ligne, et dans `crates/t3dd_editor/src/engine_settings.rs` (son module d'essais, sur l'hôte d'essai de la fenêtre) pour ceux qui appellent l'hôte ; chacun vu rouge avec sa faute : `a_note_follows_its_state_command` garde **les deux fautes de l'essai validé** (« une note écrite pour un réglage dans la fenêtre, ou qui ne suit pas son sujet ») : l'hôte d'essai déclare la note sur **un module d'essai que la fenêtre ne connaît pas** (aucun de ses noms n'est écrit dans le code de la fenêtre) ; phrase A à l'ouverture, montrée par son texte anglais rempli, puisque les tables de la fenêtre n'ont pas la clé d'un module qu'elle ne connaît pas ; l'état change et son événement part, la ligne dit B ; la commande rend une clé vide, la note s'en va ; vu rouge avec un cas écrit à la main dans la fenêtre pour ce réglage (la note du module d'essai ne vient pas), et avec l'événement non suivi (la ligne reste à A) ; `a_state_command_is_asked_once_for_every_line_that_names_it` (deux lignes, un appel ; faute : un appel par ligne) ; `a_note_button_plays_its_calls_in_one_batch_and_says_a_refusal` (faute : les appels joués un par un, ou un refus de l'hôte non dit) ; `a_note_button_never_plays_a_destroying_call` (faute : un appel `destroy`, `external` ou `admin` joué) ; `a_note_of_the_window_passes_before_a_declared_note` (faute : la note déclarée qui recouvre celle d'un geste ou de l'état du registre) ; `a_note_sentence_is_a_message_key_the_window_translates` (une clé que la table a rend la phrase en français et en anglais selon la langue de la fenêtre, remplie par nom ; une clé inconnue montre l'anglais source rempli, et dit une ligne au journal une fois par ouverture ; faute : rien montré pour une clé inconnue, la clé montrée à la place d'un texte, ou l'anglais montré quand la table a la clé) ; `the_window_draws_while_a_state_command_waits` (D2, D15 : une commande d'état d'essai qui ne répond qu'après plusieurs images ; chaque image est dessinée, la ligne sans note, une touche envoyée pendant l'attente est prise à l'image suivante, puis la note arrive ; faute : un appel qui attend sa réponse) ; `a_declared_note_costs_nothing_while_it_stays_the_same` (D4 : des images sans événement, **aucune allocation à l'image** au compteur de l'essai ; puis un événement dont la réponse redit les mêmes mots, **aucun `said::Said` neuf ni pose de mots** ; faute : une note relue ou reposée à l'image, ou reposée à une réponse qui ne change rien) ; `notes_survive_the_reading_of_their_events` (le second abonnement et son ordre : un changement d'état entre l'abonnement et l'appel est vu ; faute : l'appel avant l'abonnement, un changement d'état entre les deux, la ligne garde l'ancienne note ; ou un réabonnement par union) ; `a_refused_subscription_leaves_no_note_and_says_it_once` (`subscribe` rend `None` : aucune note déclarée, une ligne au journal, une seule ; faute : la ligne répétée à chaque passage). Aucun réglage neuf.]* | `settings_origin.rs`, le branchement dans `config.rs` | L3 ; la demande I validée et codée dans `t3dd_settings` (lot de `reglages.md`) | idem |
| | **Essais et leur faute** : `a_note_follows_its_state_command` (une note écrite pour un réglage dans la fenêtre, ou qui ne suit pas son sujet) | | | |
| **L4b `reglages-titres`** | un titre court et une catégorie pour chaque réglage déclaré dans `develop` (`setting`, `task`, `memory`, la fondation, la compilation, les commandes, `ecs`, `frame`, `project`, `scene`, `gpu`, `input`, `link`, `mcp`, `keeper`), dans les fichiers de déclaration de chaque crate, par une demande à son design (une ligne chacun) ; les crates `t3dd_controls` et `t3dd_editor` écrivent les leurs à leur entrée (E1, E2) | les fichiers de déclaration de chaque crate, par exception de fichiers accordée par l'agent qui conduit (aucun tenu par un lot ouvert) | la demande B validée et codée dans `t3dd_settings` (lot de `reglages.md`) ; L3 | idem ; le nombre de réglages sans titre publié par `setting.coverage.check` est zéro |
| | **Essais et leur faute** : `every_declared_setting_has_a_title` (un réglage montré sous son nom technique) | | | |
| **L4 `reglages-pages-des-modules`** | les pages tirées du schéma et des modules (§3.6) ; le champ `engine` de `PAGES` et la page de repli retirés, les pages « Préférences » du web gardées ; les trois états d'un module, le module éteint dit par un bandeau en tête de sa page, avec « Allumer », à la place de la note de chacune de ses lignes (amendement 5) ; le module d'essai ; **la couleur et le vecteur** d'un réglage, chacun par son composant (le champ de couleur, le champ de vecteur), quand la première déclaration les emploie — L4 tient `config.rs` (amendement 5, point 13 (m)) | `settings_pages.rs` (neuf), `config.rs` (le champ retiré), un module d'essai dans les essais de `t3dd_editor` | L3 et L4b (dans la file) ; la demande B validée et codée dans `t3dd_settings` (lot de `reglages.md`) ; l'hôte des modules dans l'hôte de l'éditeur pour l'essai des trois états | idem ; aucune liste de domaines dans l'éditeur |
| | **Essais et leur faute** : `a_module_declares_its_settings_and_the_window_shows_them_without_editor_code` (un module qui devrait écrire son interface) ; `an_absent_module_has_no_page_and_no_line` (un module non choisi qui pèse) ; `an_off_module_is_shown_and_its_settings_written` (un module éteint caché ou figé) ; `a_line_of_an_absent_module_stays_in_the_project_file` (une ligne perdue) ; `a_setting_without_a_title_shows_its_name_and_is_reported` (une ligne qui manque) ; `an_editor_preference_goes_to_the_web_page_its_category_names` (une préférence rangée par une liste de l’éditeur) ; `a_color_and_a_vector_have_their_field` (une couleur ou un vecteur d’un réglage lus sans se régler, amendement 5) ; garde `no_source_of_the_settings_window_names_a_domain` (une liste écrite à la main qui revient) | | | |
| **L5 `reglages-recherche`** | la recherche sur le nom, le titre, la phrase et l'unité ; les filtres `@modifié`, `@masqué`, `@attente`, `@source:…` (`@source:all_projects` pour Global), `@module:…` ; `editor.settings.open {search}` (pas 2 d'`editeur.md`) l'emploie | `settings_search.rs` (neuf), le branchement dans `config.rs` | L4 | idem |
| | **Essais et leur faute** : `search_finds_a_setting_by_a_word_of_its_help` (une recherche par nom seul) ; `the_modified_filter_lists_what_a_source_sets` (un filtre faux) ; `searching_allocates_only_when_the_words_change` (une allocation par image pendant la recherche) ; l'essai `open_by_name_scrolls_to_the_line_and_focuses_it` est au pas 2 d'`editeur.md`, qui donne à la commande tous ses arguments | | | |
| **L6 `reglages-fichiers`** | le volet des fichiers (lignes gardées, conflits de fusion, changé sur le disque, « Relire ») ; les versions d'avant du fichier du projet, du fichier Global et du fichier du joueur (alerte du système, puis relecture) ; exporter, importer, comparer | `settings_files.rs` (neuf), le branchement dans `config.rs` | L5 | idem |
| | **Essais et leur faute** : `a_file_changed_by_hand_is_offered_again_when_the_window_comes_back` (un fichier relu en plein geste, ou jamais) ; `restoring_a_previous_version_reloads_the_values` (une version remise sans effet) ; `the_restored_version_is_kept_too` (une remise qui perd la version remplacée) ; `export_then_import_gives_the_same_values` (un export incomplet) | | | |
| **L7 `reglages-scene`** | la cible « Cette scène » pour les réglages d’un monde, par `scene.setting.*`, annulable, enregistrée avec la scène ; les lignes par adresse dans la fenêtre (`nom@piste`, `nom@output:…`, `nom@user:…`), lues par `setting.get` et réglées par leur commande (amendement 5) | `settings_scene.rs` (neuf), le branchement dans `config.rs` | L6 ; le document de scène dans l'éditeur (pas 11 d'`editeur.md`) | idem |
| | **Essais et leur faute** : `a_scene_value_is_one_undo_step` (une valeur de scène sans annulation) ; `a_value_of_a_world_an_output_or_a_person_has_its_line` (une valeur par adresse invisible dans la fenêtre) ; `a_host_wide_setting_offers_no_scene_target` (un réglage de portée globale écrit dans une scène) ; `a_scene_value_is_saved_with_the_scene` (une valeur perdue à l'enregistrement) | | | |
| **L8 `reglages-plateformes-et-niveaux`** | « Pour une plateforme… » sur chaque ligne ; la page « Plateformes » (fichiers, conditions, ordre, ce qui s'applique ici) ; la page « Niveaux » (sélecteurs, profils, différences) ; « Voir sur d'autres machines » | `settings_platforms.rs`, `settings_levels.rs` (neufs), le branchement dans `config.rs` | L7 (pour l'ordre des fichiers ; peut partir après L6 si L7 attend le pas 11) ; `niveaux-de-rendu.md` pour la page « Niveaux » | idem |
| | **Essais et leur faute** : `a_platform_value_applies_only_where_its_conditions_hold` (une valeur de plateforme qui fuit) ; `a_level_value_is_shown_as_coming_from_its_level` (un niveau invisible) ; `the_machine_check_shows_a_small_and_a_big_machine` (une règle de machine jamais vue) | | | |
| **L9 `reglages-demandes-des-agents`** | une demande d'agent d'écrire un réglage `admin` (un jeton en attente) montrée sur sa ligne et en notification du système, « Accepter » ou « Refuser » | `settings_requests.rs` (neuf), le branchement dans `config.rs` | L8 ; le lien de l'éditeur ouvert (pas 3) | idem |
| | **Essais et leur faute** : `an_agent_admin_write_waits_for_the_person` (un agent qui accorde ses propres droits) ; `refusing_leaves_the_value_unchanged` (un refus qui écrit quand même) | | | |
| **L10 `reglages-banc`** | `bench/editeur-reglages` : ouverture, glisser, glisser sous la mire `editor-cadence` ; et, par l'amendement 6 (brouillon), « outillage, premier appel » et « outillage, appel », dans la construction `dev-tools`, **après L3c** | `bench/editeur-reglages/` (le pas 1 d'`editeur.md` possède `bench/editeur-au-repos/` et `bench/editeur-interface-locale/`, nommés) | L2 ; le pas 3b d'`editeur.md` et `mires-L6` fusionnés ; L3c pour les scénarios « outillage » (amendement 6) | chiffres publiés, fiche du banc ; un agent de mesures l'écrit |
| **L3c `reglages-page-developpement`** (amendement 6, brouillon ; dans la file d'`editeur.md` §14.2, juste après L3, ou juste après L3b une fois l'amendement 5 versé, et avant L4b) | la feature `dev-tools` et son essai de construction livrée (point 2) ; le fournisseur `dev` déclaré à l'hôte avec le transport de la crate de la demande T et sa description du lancement, `command.provider.enable` à la première vue de la page, les noms tirés du catalogue lu (point 3) ; la recherche du dépôt et `editor.dev_tools.repository` (`admin`) (point 5) ; les cinq réglages passés au transport (point 11) ; le programme de Cargo lu dans `project.cargo.program`, les lignes `project.*` de `LEFT_OUT` retirées une fois `core-reglages-projet-lies` fusionné ; les lignes servies par ce fournisseur avec les pièces de toutes les autres (marque « Défaut » ou « Dépôt », provenance, retour, essai à blanc par l'option de l'appel, note) ; l'enregistrement des lignes appliquées ensemble ; la marque d'en-tête ; les bandeaux et « Réessayer » par `ActionLine` ; les mots dans `labels.rs`, en quinze langues | `dev_tools.rs` (neuf, sous la feature : le fournisseur `dev`, sa description du lancement, la recherche du dépôt), `settings_development.rs` (neuf, sous la feature : la page) ; la page dans `config.rs` (une `PageDecl` de plus, la dernière) ; le choix des commandes par fournisseur et les lignes `project.*` de `LEFT_OUT` dans `engine_settings.rs` ; le fournisseur déclaré au démarrage de l'hôte dans `engine_host.rs` ; le mot « Dépôt » dans `settings_origin::level_mark` ; `app.rs` (jouer les réponses) ; les cinq réglages avec ceux de l'éditeur (`settings.rs`) ; `labels.rs` ; `guard.rs` (les fichiers de la feature) ; le `Cargo.toml` de la crate (la feature `dev-tools` ; la crate du transport et l'option `federation` de `t3dd_command`, prises sans condition, puisque l'éditeur fédère l'outil `t3dd` : par le lot de la fenêtre des modules s'il est fusionné avant, sinon par L3c [5. 2]) ; `docs/help/en/editor/editor.md` | L3 (et L3b) ; `reglages-reponses-publiques`, `commandes-outillage-appel`, `outils-reglages-dev`, `commandes-federation`, `core-reglages-projet-lies` et `core-transport-par-processus` fusionnés (point 16) ; la demande R versée ; **l'accord du mainteneur pour télécharger `process-wrap` 11.1.0 et `windows` 0.101** | essais verts ; contrôle complet ; relecture complète ; conformité ; `cargo deny` repassé ; essayé en fenêtre, page ouverte et valeur écrite, une fois à la fin |
| | **Essais et leur faute** (ceux du transport, de l'arbre et de l'attente sont dans la crate de la demande T, point 6) : `a_shipped_build_holds_nothing_of_the_development_page` (la page, le fournisseur ou la recherche du dépôt dans un éditeur livré) ; `a_shipped_editor_keeps_a_dev_tools_line_of_a_file_unapplied` ; `the_development_page_comes_last` ; `the_tool_commands_enter_the_registry_from_its_catalogue_at_the_first_view` (un chemin à côté du registre, ou un catalogue lu à l'ouverture de l'éditeur) ; `the_page_finds_its_commands_by_their_forms_in_the_catalogue` (un nom `dev.…` écrit dans l'éditeur) ; `a_dry_run_is_offered_by_the_class_of_the_command` ; `retry_enables_the_provider_again_and_reads_its_settings_again` (« Réessayer » qui garde un réglage d'avant) ; `a_tool_call_goes_through_the_gate_and_the_calls_log` ; `a_tool_answer_goes_to_the_source_of_its_caller` ; `the_editor_passes_its_settings_to_the_transport` (un réglage de l'éditeur que le transport ne prend pas) ; `the_cargo_program_comes_from_its_setting` ; `the_repository_rule_finds_the_tree_the_editor_was_built_in` ; `the_repository_search_runs_on_the_transport_thread` ; `a_repository_without_the_tooling_is_said_and_its_setting_offered` ; `an_agent_write_of_the_repository_waits_for_a_person` ; `the_tool_is_read_when_the_page_is_first_shown_not_at_the_window_opening` ; `no_tool_call_holds_the_window_thread_nor_a_service_place` (D2) ; `the_host_stop_stops_the_call_in_flight` ; `each_development_line_names_default_or_repository` ; `the_development_page_offers_neither_global_nor_trial` ; `lines_applied_together_are_one_save` ; `one_click_takes_a_development_value_back_to_its_default` ; `a_value_the_tool_refuses_is_said_on_its_line_and_nothing_is_written` ; `an_argument_only_setting_is_greyed_with_its_command` ; `each_code_of_the_transport_is_said_by_the_banner` ; `the_development_page_at_rest_calls_nothing_and_wakes_nothing` (D16) ; `the_window_coming_back_reads_the_tool_once` ; `no_line_reaches_the_development_page_by_its_domain`. **Dans la crate de la demande T** : `a_full_queue_answers_busy_naming_the_provider`, `a_stop_never_waits_behind_calls`, `cancelling_a_waiting_call_writes_nothing`, `cancelling_a_running_save_stops_its_tree_and_says_written_unknown`, `a_call_past_its_wait_answers_provider_timed_out_and_its_tree_is_stopped`, `a_tool_that_does_not_build_answers_provider_failed_with_the_tail_of_its_errors`, `a_dead_transport_thread_is_born_again_at_the_next_call`, `the_outputs_of_a_call_are_removed_at_its_end`, `only_outputs_older_than_the_upper_bound_of_the_wait_are_removed_at_birth` (un fichier d'un appel vivant effacé), et les essais de l'arbre et de l'attente du point 6 | | | |

Aucun lot de ce design ni du calibreur ne possède le même fichier en même temps : ils passent dans la file
unique de l'éditeur (`editeur.md` §14.2), un à la fois ; `config.rs` et `command.rs` passent d'un lot au
suivant dans l'ordre de cette file. Chaque lot vit dans son arbre de travail, sur sa branche (DEC-062).

## 15. Amendements

Les amendements sont rangés un par fichier (texte intact), un amendement long en suites ; l'index dit en une ligne ce que porte chaque fichier :

| Fichier | Amendements | Lignes |
|---|---|---|
| [amendements/README.md](editeur-reglages/amendements/README.md) | 1-6 | 375 |

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-11
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-12-11 (« Validé, on code (Recommandé) ») (DEC-312) ; lignes écrites à sa demande par l'agent qui conduit, comme pour `editeur.md` (DEC-289).
