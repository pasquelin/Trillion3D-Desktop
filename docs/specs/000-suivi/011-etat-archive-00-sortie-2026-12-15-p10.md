# Archive de l'état du projet — sorties de ETAT.md du 2026-12-15 (partie 10/11)
Index : [ETAT-archive.md](001-etat-archive.md)

### Sorti de « Chantiers » le 2026-12-15 (texte intact)

### Ce que la relecture du 2026-11-16 a établi

| Objet | Contrôlé | Résultat |
|-------|----------|----------|
| Specs de l'app de référence | un peu plus de 200 affirmations, dans le source de l'app de référence : cinq à huit par spec, les défauts graves et les chiffres d'abord | 6 fausses, une quinzaine imprécises : toutes corrigées, avec les défauts et les exigences qui s'appuyaient dessus. Aucun extrait de code ni nom de fichier de l'app de référence ; les termes internes relevés sont remplacés par des descriptions neutres. |
| Études de Trillion3D | environ 75 affirmations, dans le source de Trillion3D | 1 fausse, quelques imprécises : corrigées. Exigences reformulées en propositions ; ce qui vient de l'app de référence est signalé dans chaque étude ; les limites du web sont devenues des règles de l'export. |
| Stack imposée | résolue en entier hors du workspace : 820 paquets | aucune licence GPL ou LGPL imposée ; trois dépendances tiraient une licence refusée par DEC-061 : `rs-utcp` (écartée), `quinn` (option coupée), `kira` (écartée depuis, DEC-185 : le mélangeur est écrit sur `cpal`) |
| Outillage | compilation, format, lints, tests, conformité, générateurs | tout passe ; les générateurs ne produisent aucun écart |


### Ce que la troisième revue a établi et corrigé

Relecture indépendante de toute la préparation, demandée par le mainteneur le même jour.

| Objet | Contrôlé | Résultat |
|-------|----------|----------|
| Specs de l'app de référence | 96 autres affirmations, dans le source de l'app de référence | 1 fausse (le thread audio est actif par défaut dans un jeu), 9 imprécises, 1 interprétation erronée (l'app de référence recouvre déjà simulation et rendu), des manques non annoncés : corrigés dans 26 specs, chaque fait revérifié dans le source ; les manques sont annoncés en section 15. Aucun code ni nom interne de l'app de référence. |
| Études de Trillion3D | 47 affirmations, dans le source de Trillion3D | aucune valeur fausse ; 1 provenance fausse et 5 imprécisions : corrigées dans les 9 études. Chacune porte maintenant sa date de lecture et sa section « Ce qui vient de l'app de référence : ne se reprend pas ». |
| Portes automatiques | essayées sur une copie du dépôt | toutes tiennent ; deux failles corrigées dans `tools/check-conformite.sh` : la porte se contournait par le manifeste d'une crate, et le dossier de build d'un arbre de travail donnait de fausses erreurs |
| Cohérence du plan | 72 décisions, 32 risques, techniques, critères, crates et designs, recoupés par script | aucun identifiant orphelin ; la stack existe aux versions déclarées sur le registre public |
| Décisions du mainteneur | DEC-069 à DEC-072 | L'app de référence est le minimum : critères C-10 et C-11 ; les techniques les plus récentes ; rien de ce que Trillion3D tient de l'app de référence n'entre ; les maths sont communes (`t3dd_math`) |


### Relecture de conformité des revues, et questionnaire

Le mainteneur a demandé de relire les changements avant leur commit. Quatre agents de
conformité ont relu le diff par lot : socle, plan, specs, études.

| Lot | Écarts trouvés | Suite |
|-----|----------------|-------|
| Outillage | le contrôle des fichiers interdits ne voyait plus rien dans un dossier nommé `target` ; la porte se contournait encore par `tools/crates.tsv` ; le code hors de `crates/` échappait au vocabulaire et au contrôle d'`unsafe` | corrigé : seul le dossier de build de la racine est écarté, la liste des crates dispensées de la porte est figée dans le script, tout le code du dépôt est contrôlé ; douze cas de violation essayés sur une copie |
| Specs | deux passages suivaient le code de l'app de référence pas à pas, dont un rapportait deux de ses commentaires ; dix écarts majeurs (limites du backend Metal de l'app de référence écrites comme limites de la plateforme, exigences qui imposaient un mécanisme, valeurs par défaut sans origine) | corrigé dans 24 specs par deux agents lecteurs, chaque valeur par défaut revérifiée dans le code et dans la configuration |
| Études | trois passages rangeaient parmi ce qui est du mainteneur, ou « se transpose tel quel », ce que l'étude dit repris de l'app de référence ; une même origine dite différemment d'une étude à l'autre | corrigé dans les 9 études : chaque élément est rangé dans une de trois classes (établi venir de l'app de référence, origine à établir, du mainteneur) |
| Règles et plan | critères C-10 et C-11 mesurés à des chantiers différents selon le document ; une fusion sans le mainteneur dans le déroulé d'un chantier ; des lots de P0 qui partageaient des fichiers ; des faits de plateforme écrits sans réserve | corrigé ; P0 se fait en quatre lots, l'un après l'autre |

Le mainteneur a répondu à huit questions : DEC-073 à DEC-077, et la confirmation de
DEC-069 (le double est une cible) et de DEC-070 (tous les designs).

Ce contrôle a une limite : les corrections ont été vérifiées par des contrôles ciblés,
passage par passage, et par les contrôles automatiques. Elles n'ont pas été relues une
seconde fois en entier par un agent de conformité.

Ce que cette relecture **n'est pas** : une relecture humaine, ni un contrôle exhaustif.
Une affirmation non contrôlée n'est pas une affirmation confirmée. Chaque chantier
commence toujours par relire ses specs.

Lectures à compléter avant leur chantier, listées en section 15 des specs concernées. Le 2026-12-05
(DEC-290), la campagne « finir les specs » a comblé tout le reste des deux anciens tableaux (interface,
éditeur à l'exception de ce qui suit, ombres, animation, physique, monde, versions et identités, réglages,
cœurs d'Apple, éclairage groupé, jeu livré, réseau, réplication de la physique, rééchantillonnage par
réservoirs, schémas de l'export web). Le même jour, une seconde passe a lu les éditeurs d'assets spécialisés, l'accessibilité,
la saisie des langues, le déchargement d'un module (`editeur.md` § 22), le séquenceur et l'outillage d'animation
(`animation.md` § 17), la sortie du cook de cinq types d'asset, Interchange et la surveillance de fichiers de macOS
(`assets-registre-et-cook.md` flux 4, 7 et 8) ; ne restent que de petits reliquats. Reste :

| Spec ou source | Ce qui manque | Avant |
|----------------|---------------|-------|
| `editeur.md` | reste après la lecture du 2026-12-05 (§ 22) : éditeur de matière paramétrique (instance), éditeur de l'asset physique d'un squelette, modelage de maillage, poils et vêtements, anneau de focus, ce que voit VoiceOver quand la réponse accessible est coupée, composition sous Linux, texte multiligne, références à une ligne de table renommée | P8 |
| `animation.md` | reste après la lecture du 2026-12-05 (§ 17) : éditeur de graphe d'un Control Rig, outils de transition entre poses, notion de prise d'un plan, rendu de séquence par graphe, valeur par défaut de l'évaluation asynchrone d'une séquence neuve | P8 |
| `assets-registre-et-cook.md` | reste après la lecture du 2026-12-05 (flux 4, 7, 8) : couples exacts de cartes de shaders cuits par plateforme, sort de la donnée d'import d'Interchange à la cuisson et son export, effet de la protection de la vie privée de macOS sur la surveillance, latence réelle de la surveillance (à mesurer), volumes réseau d'Apple | les designs de P4 ; P8 pour l'export d'Interchange |
| `shaders-et-pipelines.md` | nombre réel de permutations et de pipelines d'une scène type, efficacité réelle du précache, efficacité GPU des variantes spécialisées : bancs | les designs de P2 |
| `trillion3d-interface.md` (étude) | captures de référence (aucune prise : il faut lancer l'éditeur web), liste complète des icônes de sorte de fichier | les designs de P3b |


### Sorti de « Vérifications de la préparation » le 2026-12-15 (texte intact)

