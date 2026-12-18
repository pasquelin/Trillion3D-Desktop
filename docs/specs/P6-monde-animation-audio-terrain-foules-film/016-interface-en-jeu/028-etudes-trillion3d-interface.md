# L'interface de Trillion3D Editor — référence pour Trillion3D Desktop

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> **Depuis cette étude**, le mainteneur a décidé que l'éditeur serait bâti sur le système
> d'interface du moteur, et non sur egui (DEC-040). Les questions de la section 9 qui
> portent sur egui (Q-1 à Q-8, Q-12, Q-17, Q-20 en partie, Q-21, Q-22 et Q-23) sont closes par DEC-040 ;
> la charte, les règles et l'inventaire des composants restent la référence.

> **Date de lecture (T3D-11).** Lu le 2026-11-16, dans l'état de `Trillion3D-Editor` au dernier commit
> `c44c2e38` du 16 novembre 2026 (relevé par `git log -1`, lecture seule). L'éditeur épingle un commit du
> moteur plus ancien que celui de l'étude du moteur (voir l'étude de l'export web). Relire avant de s'en
> servir si l'éditeur a avancé.

Document de référence, rédigé par lecture seule de `Trillion3D-Editor/`.
Le mainteneur veut que l'interface de Trillion3D Desktop garde le **style visuel** de celle de Trillion3D (charte, jetons, composants : DEC-019). Ce document décrit ce style assez précisément pour qu'on le reproduise
sans rouvrir Trillion3D. Il ne propose aucune architecture : il formule des propositions d'exigences (§ 9) et pose des
questions (§ 9) que le design tranchera.

> **Provenance (DEC-060, T3D-10).** La charte visuelle (couleurs, gabarits, rayons, comportements des composants) vient d'une autre application du mainteneur, « AI Desktop Studio » (ADS) : l'éditeur est né comme son portage, et ses feuilles de style de base en étaient des copies octet pour octet (§ 1.1) ; l'éditeur la fait évoluer seul depuis le 7 novembre 2026, et `editor.css` y ajoute son propre. Ses jetons, rayons et gabarits sont donc **du mainteneur** (classe 3 de `docs/regles/11-trillion3d.md`) : relu le 2026-11-16, ni l'`AGENTS.md` de l'éditeur ni celui d'ADS, ni les feuilles de style d'ADS, ne les rapportent à l'app de référence, et un test d'ADS en mesure les contrastes. Deux nuances, établies dans ADS : la feuille de base dit la palette « accordée à l'interface de référence » sans nommer celle-ci (**origine à établir**, un indice) ; et des commentaires d'ADS rapportent à l'app de référence quelques comportements de composants (le glisser sur le champ numérique lui-même, le bouton de parcours du sélecteur de fichier, la barre d'aimantation, les profils de navigation) : **établi du tiers**, voir § 9.3. Ce qu'ADS tenait avant l'éditeur n'a pas été lu plus loin. En revanche, la **disposition par défaut** des panneaux, leurs **noms** (Place Actors, Outliner, Details, Content Browser, Output Log), ceux des modes (Landscape, Foliage, Sequencer), les réglages et valeurs par défaut du mode Landscape, ainsi que le profil de navigation nommé d'après de l'app de référence, **viennent de l'app de référence** (classe 1) : l'`AGENTS.md` de l'éditeur demande « a professional editor's layout… same panels in the same places… same names, same shortcuts », et ses audits (`audit-vue-organiseur`, `audit-contenu-outils`, `audit-paysage`, `audit-vegetation`, `audit-sequencer`) comparent chaque panneau et chaque mode, fonction par fonction, à « l'éditeur de référence » dont ils citent les dossiers du source de l'app de référence. Cela ne se reprend pas (DEC-037, DEC-071) ; Trillion3D Desktop choisit ses propres noms et sa propre disposition dans le design. Voir « Ce qui vient de l'app de référence » au § 9.3.

Conventions : les chemins sont relatifs à `Trillion3D-Editor/` ; les noms de jetons CSS
(`--color-panel`), de composants (`PropertySection`) et de constantes (`PANEL_HEAD`) sont ceux du
code de Trillion3D et servent de repères. `[à vérifier]` marque ce que je n'ai pas pu établir.

---


## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, l'en-tête, les sections courtes et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-01-1-ce-qu-est-l-editeur-trillion3d.md](029-etudes-trillion3d-interface-ce-qu-est-l-editeur-trillion3d.md) | 104 | 1. Ce qu'est l'éditeur Trillion3D … 1.3 Organisation générale de l'écran |
| [02-01-2-charte-visuelle.md](030-etudes-trillion3d-interface-charte-visuelle.md) | 215 | 2. Charte visuelle … 2.10 Densité visuelle, impression d'ensemble |
| [03-01-3-regles-des-panneaux.md](031-etudes-trillion3d-interface-regles-des-panneaux.md) | 118 | 3. Règles des panneaux … 3.4 Comportements communs |
| [04-01-4-composants-partages.md](032-etudes-trillion3d-interface-composants-partages.md) | 223 | 4. Composants partagés … 4.15 Autres |
| [05-01-5-interaction.md](033-etudes-trillion3d-interface-interaction.md) | 116 | 5. Interaction … 5.7 Retours visuels |
| [07-01-7-organisation-de-l-editeur.md](034-etudes-trillion3d-interface-organisation-de-l-editeur.md) | 96 | 7. Organisation de l'éditeur … 7.6bis Autres surfaces |
| [08-01-8-interface-en-jeu-gui.md](035-etudes-trillion3d-interface-interface-en-jeu-gui.md) | 90 | 8. Interface en jeu (GUI) … 8.4 Liaison avec le jeu |
| [09-01-9-propositions-et-questions-pour-trill.md](036-etudes-trillion3d-interface-propositions-et-questions-pour-trill.md) | 193 | 9. Propositions et questions pour Trillion3D Desktop … 9.3 Ce qui vient de l'app de référence : ne se reprend pas (T3D-10) |
| [12-01-12-releve-complementaire-du-5-decembre.md](037-etudes-trillion3d-interface-releve-complementaire-du-5-decembre.md) | 99 | 12. Relevé complémentaire du 5 décembre 2026 : états des composants, icônes, mouvement, captures (DEC-290) … 12.7 Ce qui vient de l'app de référence (rappel pour cette partie) |

## 1. Ce qu'est l'éditeur Trillion3D
[01-01-1-ce-qu-est-l-editeur-trillion3d.md](029-etudes-trillion3d-interface-ce-qu-est-l-editeur-trillion3d.md)
### 1.1 Rôle
[01-01-1-ce-qu-est-l-editeur-trillion3d.md](029-etudes-trillion3d-interface-ce-qu-est-l-editeur-trillion3d.md)
### 1.2 Pile technique de l'interface
[01-01-1-ce-qu-est-l-editeur-trillion3d.md](029-etudes-trillion3d-interface-ce-qu-est-l-editeur-trillion3d.md)
### 1.3 Organisation générale de l'écran
[01-01-1-ce-qu-est-l-editeur-trillion3d.md](029-etudes-trillion3d-interface-ce-qu-est-l-editeur-trillion3d.md)
## 2. Charte visuelle
[02-01-2-charte-visuelle.md](030-etudes-trillion3d-interface-charte-visuelle.md)
### 2.1 Couleurs de surface
[02-01-2-charte-visuelle.md](030-etudes-trillion3d-interface-charte-visuelle.md)
### 2.2 Texte
[02-01-2-charte-visuelle.md](030-etudes-trillion3d-interface-charte-visuelle.md)
### 2.3 Accent et états
[02-01-2-charte-visuelle.md](030-etudes-trillion3d-interface-charte-visuelle.md)
### 2.4 Teintes de domaine (glyphes seulement)
[02-01-2-charte-visuelle.md](030-etudes-trillion3d-interface-charte-visuelle.md)
### 2.5 Axes, séries, outils de dessin
[02-01-2-charte-visuelle.md](030-etudes-trillion3d-interface-charte-visuelle.md)
### 2.6 Typographie
[02-01-2-charte-visuelle.md](030-etudes-trillion3d-interface-charte-visuelle.md)
### 2.7 Espacements, gabarits, densité
[02-01-2-charte-visuelle.md](030-etudes-trillion3d-interface-charte-visuelle.md)
### 2.8 Rayons, bordures, ombres
[02-01-2-charte-visuelle.md](030-etudes-trillion3d-interface-charte-visuelle.md)
### 2.9 Icônes
[02-01-2-charte-visuelle.md](030-etudes-trillion3d-interface-charte-visuelle.md)
### 2.10 Densité visuelle, impression d'ensemble
[02-01-2-charte-visuelle.md](030-etudes-trillion3d-interface-charte-visuelle.md)
## 3. Règles des panneaux
[03-01-3-regles-des-panneaux.md](031-etudes-trillion3d-interface-regles-des-panneaux.md)
### 3.1 Structure d'un panneau
[03-01-3-regles-des-panneaux.md](031-etudes-trillion3d-interface-regles-des-panneaux.md)
### 3.2 Écarts encore ouverts (au moment de la lecture)
[03-01-3-regles-des-panneaux.md](031-etudes-trillion3d-interface-regles-des-panneaux.md)
### 3.3 Alignements et lecture
[03-01-3-regles-des-panneaux.md](031-etudes-trillion3d-interface-regles-des-panneaux.md)
### 3.4 Comportements communs
[03-01-3-regles-des-panneaux.md](031-etudes-trillion3d-interface-regles-des-panneaux.md)
## 4. Composants partagés
[04-01-4-composants-partages.md](032-etudes-trillion3d-interface-composants-partages.md)
### 4.1 Boutons
[04-01-4-composants-partages.md](032-etudes-trillion3d-interface-composants-partages.md)
### 4.2 Champs de saisie
[04-01-4-composants-partages.md](032-etudes-trillion3d-interface-composants-partages.md)
### 4.3 Champ numérique (`NumberField`) — le composant le plus caractéristique
[04-01-4-composants-partages.md](032-etudes-trillion3d-interface-composants-partages.md)
### 4.4 Sections (`PropertySection`, `PropertySectionHead`)
[04-01-4-composants-partages.md](032-etudes-trillion3d-interface-composants-partages.md)
### 4.5 Curseur (`SliderField`, `Slider*`)
[04-01-4-composants-partages.md](032-etudes-trillion3d-interface-composants-partages.md)
### 4.6 Sélecteurs et chips
[04-01-4-composants-partages.md](032-etudes-trillion3d-interface-composants-partages.md)
### 4.7 Arbres et listes
[04-01-4-composants-partages.md](032-etudes-trillion3d-interface-composants-partages.md)
### 4.8 Onglets de documents (Dockview)
[04-01-4-composants-partages.md](032-etudes-trillion3d-interface-composants-partages.md)
### 4.9 Champ de fichier (`AssetField`)
[04-01-4-composants-partages.md](032-etudes-trillion3d-interface-composants-partages.md)
### 4.10 Menus, menus contextuels, volets
[04-01-4-composants-partages.md](032-etudes-trillion3d-interface-composants-partages.md)
### 4.11 Barres d'outils (`Toolbar`)
[04-01-4-composants-partages.md](032-etudes-trillion3d-interface-composants-partages.md)
### 4.12 Boîtes de dialogue (`ModalWindow`, `WindowShell`)
[04-01-4-composants-partages.md](032-etudes-trillion3d-interface-composants-partages.md)
### 4.13 Notifications et progression
[04-01-4-composants-partages.md](032-etudes-trillion3d-interface-composants-partages.md)
### 4.14 Bulles (`TooltipHost`)
[04-01-4-composants-partages.md](032-etudes-trillion3d-interface-composants-partages.md)
### 4.15 Autres
[04-01-4-composants-partages.md](032-etudes-trillion3d-interface-composants-partages.md)
## 5. Interaction
[05-01-5-interaction.md](033-etudes-trillion3d-interface-interaction.md)
### 5.1 Vue 3D : navigation
[05-01-5-interaction.md](033-etudes-trillion3d-interface-interaction.md)
### 5.2 Sélection
[05-01-5-interaction.md](033-etudes-trillion3d-interface-interaction.md)
### 5.3 Manipulateurs
[05-01-5-interaction.md](033-etudes-trillion3d-interface-interaction.md)
### 5.4 Raccourcis
[05-01-5-interaction.md](033-etudes-trillion3d-interface-interaction.md)
### 5.5 Glisser-déposer
[05-01-5-interaction.md](033-etudes-trillion3d-interface-interaction.md)
### 5.6 Annulation et historique
[05-01-5-interaction.md](033-etudes-trillion3d-interface-interaction.md)
### 5.7 Retours visuels
[05-01-5-interaction.md](033-etudes-trillion3d-interface-interaction.md)
## 6. Texte et langues

### 6.1 Les 15 langues

`fr` (référence, **seule langue dans le paquet de départ**), `en`, `de`, `es`, `hi`, `id`, `it`,
`ja`, `ko`, `pt`, `ru`, `tr`, `vi`, `zh` et `ar` (**droite à gauche**, `dir="rtl"` sur `<html>` ;
`lang` suit). Les 14 autres sont chargées à la demande, une par bloc. Le réglage est `system`
(langue du navigateur) ou une langue choisie, mémorisé. Il existe une pseudo-locale (développement
seulement) qui rend le français accentué pour détecter les chaînes oubliées.

### 6.2 Organisation

Textes dans `src/i18n/<langue>/<section>.json`, **une racine par section** (`menus`, `gui`, `viewport`,
`inspector`, `details`, `commands`, `shortcuts`, `settings`, `engineFields`, …, ~35 fichiers par
langue). Clés **anglaises**, un seul espace de noms. Le français et l'anglais s'écrivent à la main ; **les
13 autres sont construites** (`pnpm i18n:assemble`) à partir d'une mémoire de traduction (empreintes de
6 caractères du SHA-256 de l'anglais et du français de chaque ligne) : une ligne dont le français ou
l'anglais change retombe seule en anglais dans les 13 langues, sa traduction est mise de côté (`stale`),
et la passe suivante la retraduit. Traduction par sous-agents (« une langue, une partie »), glossaire
(`scripts/i18n/glossary.json`), `TRANSLATOR.md`, vérifieur (`check.ts`).

### 6.3 La règle « aucun texte en dur »

Garde automatique `src/no-hardcoded-text.test.ts` : tout composant et tout module est lu en texte ; les
attributs « dits » (`alt`, `aria-label`, `placeholder`, `title`, `label`, `description`, `hint`,
`heading`, `message`, `summary`, `tooltip`, `caption`, `aria-valuetext`…) ne peuvent pas porter un
littéral. À cela s'ajoutent `known-keys.i18n.test.ts` (toute clé utilisée existe), `dynamic-keys`,
`allLanguages.test.ts` (aucune ligne restée en anglais, mêmes `{{trous}}`, toutes les formes de pluriel,
pas de guillemet ASCII), `no-l'app de référence.test.ts` (le mot « L'app de référence » est interdit dans l'interface). Les
guillemets sont ramenés au style de la langue à l'application.

### 6.4 Libellés générés depuis le schéma du moteur

- `public/engine/schema.json` (≈ 577 Ko) est **généré depuis les tables du moteur** (`pnpm engine:schema`) : 52 familles, > 1 800
  réglages, qualité, 83 vues de diagnostic, champs de matières, lumières, objets, corps physiques,
  parties du ciel, options du compilateur. Chaque champ a `type`, `format` (`color`, `linear-rgb`),
  `unit`, `description` (anglais), `default`, `minimum/maximum`, `step`, `enum`, `readOnly`, `nullable`,
  `properties`, `items`. Les formulaires **ne se dessinent jamais depuis une liste écrite à la main.**
- **Contrôle déduit du schéma** (`features/settings/schemaControl.ts`) : `object` avec propriétés →
  **section** ; `enum` → **choix** ; `boolean` → **interrupteur** ; nombre avec deux bornes et peu de
  crans → **curseur** ; nombre ouvert ou trop de crans → **champ numérique** ; liste de nombres de
  taille fixe → **vecteur** (couleur linéaire : triplet) ; `format: color` → **sélecteur de couleur
  hex** ; texte → **champ texte** ; sinon → **JSON**. Le pas est celui du schéma, entier pour un
  entier, sinon 0,01 / 0,1 / 1 selon l'étendue. Chaque nombre porte l'unité du moteur ; un angle en
  radians est montré et pris en degrés. Deux formulaires l'emploient (`SchemaForm` pour Détails,
  `SettingSchemaList` pour la fenêtre Réglages).
- **Les mots** (nom et phrase d'aide) vivent à part dans `engineFields.json` (0,7 à 1,4 Mo par langue,
  les quatre cinquièmes du total, chargés seulement quand un formulaire de champs moteur s'ouvre). Clé =
  position du champ dans le schéma : `engineFields.labels.<scope>.<champ>` pour le nom,
  `engineFields.<scope>.<champ>` pour l'aide, `<valuePrefix>.<champ>.<valeur>` pour chaque choix d'un
  menu, `<channelPrefix>.<champ>.<index>` pour chaque composante d'un vecteur ; la portée est
  `families.<famille>`, `world`, `objects.<classe>`, `compiler`, `sky.<partie>` ; un champ imbriqué
  vit sous `<scope>.<champ>Fields`. **Un champ ajouté par le moteur reçoit une clé** ; en attendant
  une traduction, `labelOf` épelle le nom de la propriété (`bloomScreenPercentage` → « Bloom screen percentage »).
  Tests : `engine-fields.i18n.test.ts` vérifie que chaque champ du schéma a ses mots dans chaque langue.
- Les **phrases d'aide anglaises** du schéma (`schema-descriptions.json`) sont séparées (3/4 du
  poids) ; les agents lisent l'anglais.
- Les **menus** sont de la donnée (`menus.ts`) : chaque ligne est une action, une commande, un
  « créer », un panneau, ou un interrupteur ; son nom et son aide viennent soit de sa commande de
  clavier (`commandTitleKey`/`commandHelpKey`), soit de `label`/`help` ; **chaque ligne a une bulle**.

---

## 7. Organisation de l'éditeur
[07-01-7-organisation-de-l-editeur.md](034-etudes-trillion3d-interface-organisation-de-l-editeur.md)
### 7.1 Menus
[07-01-7-organisation-de-l-editeur.md](034-etudes-trillion3d-interface-organisation-de-l-editeur.md)
### 7.2 Barres d'outils
[07-01-7-organisation-de-l-editeur.md](034-etudes-trillion3d-interface-organisation-de-l-editeur.md)
### 7.3 Vues et documents
[07-01-7-organisation-de-l-editeur.md](034-etudes-trillion3d-interface-organisation-de-l-editeur.md)
### 7.4 Navigateur de contenu et bibliothèque
[07-01-7-organisation-de-l-editeur.md](034-etudes-trillion3d-interface-organisation-de-l-editeur.md)
### 7.5 Mode Jouer
[07-01-7-organisation-de-l-editeur.md](034-etudes-trillion3d-interface-organisation-de-l-editeur.md)
### 7.6 Modules activables
[07-01-7-organisation-de-l-editeur.md](034-etudes-trillion3d-interface-organisation-de-l-editeur.md)
### 7.6bis Autres surfaces
[07-01-7-organisation-de-l-editeur.md](034-etudes-trillion3d-interface-organisation-de-l-editeur.md)
## 8. Interface en jeu (GUI)
[08-01-8-interface-en-jeu-gui.md](035-etudes-trillion3d-interface-interface-en-jeu-gui.md)
### 8.1 Modèle de données
[08-01-8-interface-en-jeu-gui.md](035-etudes-trillion3d-interface-interface-en-jeu-gui.md)
### 8.2 Mise en page
[08-01-8-interface-en-jeu-gui.md](035-etudes-trillion3d-interface-interface-en-jeu-gui.md)
### 8.3 Éditeur d'interface (mode GUI)
[08-01-8-interface-en-jeu-gui.md](035-etudes-trillion3d-interface-interface-en-jeu-gui.md)
### 8.4 Liaison avec le jeu
[08-01-8-interface-en-jeu-gui.md](035-etudes-trillion3d-interface-interface-en-jeu-gui.md)
## 9. Propositions et questions pour Trillion3D Desktop
[09-01-9-propositions-et-questions-pour-trill.md](036-etudes-trillion3d-interface-propositions-et-questions-pour-trill.md)
### 9.1 Exigences
[09-01-9-propositions-et-questions-pour-trill.md](036-etudes-trillion3d-interface-propositions-et-questions-pour-trill.md)
### 9.2 Questions pour le design
[09-01-9-propositions-et-questions-pour-trill.md](036-etudes-trillion3d-interface-propositions-et-questions-pour-trill.md)
### 9.3 Ce qui vient de l'app de référence : ne se reprend pas (T3D-10)
[09-01-9-propositions-et-questions-pour-trill.md](036-etudes-trillion3d-interface-propositions-et-questions-pour-trill.md)
## 10. Limites de l'étude

**Ce qui manquait pour reconstruire le style** a été relevé le 5 décembre 2026 (§ 12) : les états de survol, d'appui et de focus composant par composant, les icônes les plus employées et celles des outils, les durées et courbes d'animation, la réduction du mouvement. **Reste** : les captures de référence (§ 12.5 : aucune n'a été prise, la liste à prendre est donnée), la liste complète des icônes de sorte de fichier, et le reste de la liste ci-dessous, à lire au moment du design `[à vérifier]`.

- les états survol, enfoncé et focus, composant par composant : relevés en § 12.2 (l'appui des boutons daisyUI et le focus des champs de texte restent `[à vérifier]`) ;
- le focus d'un champ texte sans anneau : l'éditeur ne dessine **aucun** anneau depuis le 15 août 2026 (§ 12.1) ; la couleur de bordure exacte reste `[à vérifier]` ;
- la liste complète des icônes employées : les plus employées et celles des outils en § 12.4 ; le reste est dans le fichier de correspondance des sortes de fichier ;
- les courbes d'animation : une seule (120 ms, `ease`) plus trois animations répétées (§ 12.3) ;
- des valeurs héritées du thème (daisyUI, châssis) plutôt que relevées dans le code de l'éditeur ;
- aucune capture de référence (§ 12.5 : liste des neuf à prendre).

**Autres limites.**

- **Aucune capture, aucune exécution.** Je n'ai pas lancé l'éditeur ; toutes les valeurs viennent du code et des
  feuilles de style, pas d'une mesure à l'écran. Les rendus réels (poids visuel des bordures, rythme, interlignes) ne sont pas vérifiés.
- **Tailwind en classes** : certaines valeurs (`p-2` = 8 px, `gap-2` = 8, `px-3` = 12, `p-2.5` = 10, `gap-0.5` = 2, `h-4` = 16)
  sont déduites de l'échelle Tailwind par défaut (4 px par pas), non d'une feuille compilée.
- **Daisy UI** : les dimensions internes des champs natifs (`input-sm`, `toggle-sm`, `select-sm`, `checkbox-sm`) viennent des
  formules du plugin (`--size-field × 8`, `--size-selector × 5`) ; l'apparence interne (marge du texte, forme du toggle) n'a pas été lue
  dans le plugin. `[à vérifier]`.
- **`@pasquelin/panels`** : lu par son README, ses types et son `styles.css` compilé (une ligne) ; ses réglages
  internes (largeur minimale d'une zone, taille de poignée réelle, ordre exact du rail) ne sont pas tous établis. Largeur par défaut de
  260 px et minimum de 140 px proviennent de commentaires du code de l'éditeur, non du code du paquet. `[à vérifier]`.
- **Raccourcis** : le registre donne G/R/S pour déplacer/pivoter/échelle et le guide dit W/E/R, ce dernier correspond au
  profil `unity`/`l'app de référence` : à confirmer. Pas relevé : la liste complète des ~1 300 lignes du registre (j'ai relevé les principaux).
- **Non lu** (ou survolé) : Sequencer/timeline, éditeur de matières (graphe), éditeur d'image (outils, calques), éditeur
  de code, Paysage/Feuillage, particules, physique, personnages et animation, Génération IA, fenêtre Réglages (contenu),
  Journal de sortie, Historique, Qualité du rendu, accueil et bibliothèque (rendu), `ActivityToasts` (empilement exact),
  `CollectionBar` (code interne), `AssetField` (code), `SchemaForm` (code), tests de contraste (`design/tokens.test.ts`), le
  bridge MCP, les 12 `docs/fr/audit-*.md`, `docs/en/`, `couverture-exemples.md`, `scripts.md`, `mcp.md`.
- **Positionnement exact** des barres posées sur le viewport (marges, ordre des groupes) : tiré de constantes (`top-2 start-2`)
  et non d'un rendu.
- **Non établi** : comment un champ texte focalisé se signale sans anneau ; si les modales ont un voile (`scrim`) derrière
  elles autre que `scrim-deep` ; la hauteur exacte de la barre de statut ; les marges internes de la fenêtre Réglages.
- **Le tracé du gizmo** (épaisseur, tailles de pointe) est celui du moteur, paramétré par `GIZMO_STYLE` ; pas relu dans
  le moteur lui-même (`Trillion3D-Motor`).
- Le dépôt Trillion3D a un `node_modules` local : `@pasquelin/panels` (v lue dans `node_modules`) peut avoir évolué depuis.

---

## 11. Sources lues

Toutes sous `Trillion3D-Editor/` sauf mention.

Documentation
- `README.md` : définition, principes (IA d'abord, modules, 15 langues), commandes.
- `AGENTS.md` : contrat d'agent ; ordres de l'auteur sur l'interface, bulles, i18n, conventions.
- `docs/fr/regles-panneaux.md` : les 12 règles de panneau et l'historique des écarts (lu en entier).
- `docs/fr/architecture.md` : principe, panneaux, actions, Détails/annulation, moteur, modules, interfaces (GUI), langues (parties lues).
- `docs/fr/guide.md` : écran, viewport, choix d'un fichier, modules, mode de jeu, éditeur d'interface (parties lues).
- `docs/fr/bibliotheque.md` : totaux de la bibliothèque (début).
- `docs/fr/dependances.md` : surfaces grisées et pourquoi (début).

Styles et jetons
- `src/styles/index.css`, `index-foundation.css` (jetons sombres, échelle de texte, thème daisyUI sombre), `index-components.css` (thème clair, gabarits `--sc-*`, densité compacte), `index-extras.css` (jauges du châssis, React Flow, bulle, curseur, absence d'anneau de focus, utilitaires), `editor.css` (teintes de domaine propres, fourmis, plancher de fenêtre, menus), `dockview-theme.css` (onglets de documents).
- `src/shared/i18n/languages.ts`, `src/shared/domain/settings.ts` (thème, densité, échelle, gizmo).
- `node_modules/@pasquelin/panels/README.md`, `dist/styles.css` : châssis (zones, rail, poignées, en-tête, icône-bouton).

Composants
- `src/components/panelStyles.ts`, `styles.ts`, `windowStyles.ts` : constantes de classes (lecture intégrale).
- `Button.tsx`, `ToolButton.tsx`, `Input.tsx`, `Select.tsx`, `Toggle.tsx`, `Checkbox.tsx`, `Radio.tsx` : boutons et champs natifs.
- `NumberField.tsx`, `VectorField.tsx`, `SliderField.tsx`, `SliderRail.tsx`, `ColorField.tsx`, `ColorSwatch.tsx`, `ToggleField.tsx`, `SelectField.tsx` : champs.
- `PropertySection.tsx`, `PropertySectionHead.tsx`, `PropertyLine.tsx`, `PropertyLabel.tsx`, `fieldDisabled.ts`, `ResetButton.tsx`, `FieldAlert.tsx` : lignes et sections.
- `Row.tsx`, `Tree.tsx`, `TreeView.tsx`, `TreeViewRow.tsx`, `MenuRow.tsx`, `ContextMenu.tsx`, `Flyout.tsx`, `Toolbar/Toolbar.tsx` : listes, arbres, menus, barres (lecture partielle, signatures et classes).
- `TooltipHost.tsx`, `Toast/Toast.tsx`, `ModalWindow.tsx`, `WindowShell.tsx`, `EmptyState.tsx`, `ProgressBar.tsx`, `Separator.tsx`, `Chip.tsx`, `Tag.tsx`, `CollectionBar/CollectionBar.tsx` (survol), `CategoryPanel/CategoryRows.tsx` (survol).
- `src/helpers/tooltip.ts`, `src/helpers/scrollRoom.ts` : placements de bulle, réserve de défilement.

Éditeur
- `src/App.tsx`, `src/features/shell/Shell.tsx`, `Header.tsx`, `StatusBar.tsx`, `Footer.tsx`, `panels.ts`, `menus.ts` : écran, disposition, menus.
- `src/features/viewport/ViewportToolbar.tsx`, `ViewportAxes.tsx`, `ViewportNavigationHint.tsx`, `LevelDocument.tsx`, `snapping.ts` : viewport.
- `src/features/play/PlayOverlay.tsx`, `play.ts` (commentaires) ; `src/features/modules/ModulesWindow.tsx`, `moduleSwitch.ts` (commentaires).
- `src/features/outliner/OutlinerRow.tsx`, `src/features/content/kindStyle.ts`, `EntryCard.tsx` : icônes de sorte, retours de dépôt.
- `src/features/details/TransformSection.tsx`, `src/features/settings/schemaControl.ts`, `fieldWords.ts` : Détails et génération depuis le schéma.
- `src/hooks/useAppearance.ts` : thème, densité, accent dérivé, échelle.
- `src/core/gesture.ts` : jetons de geste d'annulation.
- `src/engine/gizmoLook.ts`, `engineSchema.ts` (types) ; `public/engine/schema.json` (taille seulement).
- `src/shared/domain/navigationPreset.ts`, `command.ts`, `commandRegistry.ts` (liaisons) : navigation et raccourcis.

Interface en jeu
- `src/shared/domain/ui.ts` (modèle), `uiResolution.ts`, `uiTemplates.ts` (ids) ; `src/runtime/ui/uiLayout.ts`, `guiLayer.ts` (commentaires) ; `src/features/gui/guiTools.ts`, `GuiStage.tsx`.
- `src/i18n/fr/gui.json` (libellés et aides des champs) ; `fr/menus.json`, `fr/viewport.json`, `fr/engineFields.json` (début).

Tests et i18n
- `src/i18n/i18n.ts`, `src/no-hardcoded-text.test.ts` (début), `src/engine-fields.i18n.test.ts` (début).

---

## 12. Relevé complémentaire du 5 décembre 2026 : états des composants, icônes, mouvement, captures (DEC-290)
[12-01-12-releve-complementaire-du-5-decembre.md](037-etudes-trillion3d-interface-releve-complementaire-du-5-decembre.md)
### 12.1 Un fait d'ensemble : l'éditeur ne dessine aucun anneau de focus
[12-01-12-releve-complementaire-du-5-decembre.md](037-etudes-trillion3d-interface-releve-complementaire-du-5-decembre.md)
### 12.2 États par composant
[12-01-12-releve-complementaire-du-5-decembre.md](037-etudes-trillion3d-interface-releve-complementaire-du-5-decembre.md)
### 12.3 Mouvement et courbes d'animation
[12-01-12-releve-complementaire-du-5-decembre.md](037-etudes-trillion3d-interface-releve-complementaire-du-5-decembre.md)
### 12.4 Icônes
[12-01-12-releve-complementaire-du-5-decembre.md](037-etudes-trillion3d-interface-releve-complementaire-du-5-decembre.md)
### 12.5 Captures de référence
[12-01-12-releve-complementaire-du-5-decembre.md](037-etudes-trillion3d-interface-releve-complementaire-du-5-decembre.md)
### 12.6 Propositions et questions pour Trillion3D Desktop (suite)
[12-01-12-releve-complementaire-du-5-decembre.md](037-etudes-trillion3d-interface-releve-complementaire-du-5-decembre.md)
### 12.7 Ce qui vient de l'app de référence (rappel pour cette partie)
[12-01-12-releve-complementaire-du-5-decembre.md](037-etudes-trillion3d-interface-releve-complementaire-du-5-decembre.md)
