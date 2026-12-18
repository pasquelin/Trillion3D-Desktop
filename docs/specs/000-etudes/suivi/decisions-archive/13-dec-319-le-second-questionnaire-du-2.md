# Archive des décisions — partie 13/13
Index : [decisions-archive.md](../decisions-archive.md)

## DEC-319 — le second questionnaire du 2026-12-14 (2026-12-14)

Le mainteneur : « fais le now ». Questionnaire de l'agent qui conduit, quatre questions :

1. Perte prévue sur la scène « énorme maillage » de CMP-2 avant P10 (`renderer.md` question 8, écart à DEC-069) : **« Avancer la géométrie massive »** (contre la recommandation) — une partie du travail de P10 (géométrie virtualisée) est avancée pour ne jamais être plus lent que l'app de référence sur cette scène ; la première image 3D peut en arriver plus tard. L'agent qui conduit fait d'abord écrire par un architecte ce qui est avancé et dans quel ordre, puis le fait valider (DEC-233) avant tout code.
2. Téléchargements de la nuit (Slang 2026.24, `ed25519-compact` 2.6.1, `blake3` 1.8.7) : « Oui, les garder ».
3. Ctrl-C sous Windows : « Dans son lot, plus tard » (`commandes-arret-serveur`).
4. Phrases des mires traduites par un agent : « Garder, relire plus tard » — marquées à relire avant une sortie publique.


## DEC-320 — écart à T-IO-6 pour la géométrie dense (2026-12-14)

L'agent qui conduit, en validant `renderer.md` amendement 3 (DEC-233, DEC-319) : T-IO-6, géométrie dense : le conteneur range **un bloc de taille variable par groupe de paquets**, et non des blocs fixes de 64 Kio, pour une résidence au grain du groupe (16 à 18 Kio) ; un bloc de plus de 64 Kio n'est coupé que pour la couche générale. Sous Apple, une **variante de plateforme** du conteneur est écrite dans le format de la file d'entrées-sorties de Metal (morceaux de `render.dense.metal_chunk_kib`, méthodes `lz4` et `lzBitmap`, hors de la liste de T-IO-6). Le sommaire et les blocs de géométrie restent les mêmes partout. Choix tranchés par l'agent qui conduit dans l'amendement : scène de mesure fabriquée à graine fixe, brevets lus avant le code de la carte (DEC-146), `render_dense` pris par défaut (DEC-101), défaut `grow` au débordement de la réserve (une mémoire au-dessus de l'app de référence y serait dite au mainteneur), dépendances `lz4_flex` et `ruzstd` (Rust pur, MIT).

## Décisions de préparation

Aucune en attente : toutes ont été confirmées ou remplacées par le mainteneur.

## Décisions renversées

| Id | Décision | Renversée par |
|----|----------|---------------|
| DEC-011 | L'agent qui implémente ne lit pas le source de l'app de référence. | DEC-017 : tout agent peut le lire, pour comprendre et faire mieux. |
| DEC-007 | Documentation en français ; code et commits en anglais. | DEC-059 : la documentation de développement reste en français et provisoire ; la documentation d'utilisation s'écrit en anglais. |
| DEC-008 | Nom de travail « rust3D », préfixe `r3d_`. | DEC-058 : le moteur s'appelle Trillion3D Desktop, préfixe `t3dd_`. |
| DEC-109 | La bibliothèque de maths de Trillion3D, si le banc des maths la garde, est versée dans ce dépôt. | DEC-122 : le cœur prend la forme la plus rapide mesurée ; seules les méthodes qui gagnent hors du bruit sont réécrites sous nos noms ; l'égalité avec le web se traite à l'export. |
| DEC-054 | Les deux éditeurs partagent la même convention de nommage, et le même nom et les mêmes arguments quand une action existe des deux côtés. Fermait O-16. | DEC-060 : Trillion3D est une cible d'export ; nos noms l'emportent, et la correspondance des actions se fait à l'export. |
| DEC-046 | Architecte, implémenteur et conformité sur le modèle le plus capable ; mesures sur Sonnet. | DEC-084 : les règles de modèles de l'éditeur web, un modèle nommé à chaque lancement. |
| DEC-047 | Vulkan et Direct3D 12 conçus dès P2, seul Metal codé et mesuré. | DEC-148 (5) : les trois backends s'implémentent en P2 ; Vulkan et D3D12 se vérifient en CI par des pilotes logiciels. |
| DEC-051 | Particules, navigation et IA, séquenceur, terrain, végétation : place décidée à l'arrivée en P6b. | DEC-139 (particules en P6b, terrain et végétation en P6c), DEC-170 (navigation et IA : P6d) et DEC-182 (séquenceur : P6e). |
| DEC-064 | Audio : kira ou mixage maison, tranché en P6b. | DEC-185 : le mélangeur est écrit par nous sur `cpal`, sans `realtime` ; ferme O-17. |
| DEC-125 | `scene.md` validé par le mainteneur, avec ses mesures. | DEC-219 : l'accord ne vaut plus (il portait sur le commit `5c8df84`, le bloc « Validation » n'a jamais été rempli) ; `scene.md` repasse devant le mainteneur. Ses réponses Q8 à Q11 restent (Q11 précisée par DEC-221). |
| DEC-114, DEC-128 | Seuils de 10 % et de 25 % avant de prendre `hecs`. | Pas renversées : elles se lisent avec DEC-130 (plus de seuil entre deux options mesurées ; l'option plus rapide au-delà du bruit l'emporte). |

## Questions ouvertes

| Id | Question | Bloque | Proposition |
|----|----------|:---:|-------------|
| **O-18** | Qualité d'image (C-11) : quelle mesure d'écart, quelle mesure de stabilité ? Et quelle référence si le rendu hors temps réel de l'app de référence ne tourne pas sur la machine de référence ? | à la porte de `image-finale.md`, en P3c ; la référence s'essaie en P2 | Le principe est fixé par DEC-069, le calendrier par DEC-074, la référence par DEC-075 : chaque moteur est comparé au rendu hors temps réel de l'app de référence, et l'écart du moteur doit être plus faible que celui de l'app de référence. Restent à choisir par la mesure : la mesure d'écart perceptuel et la mesure de stabilité d'une image à l'autre, que `image-finale.md` arrête. |

La question que posait l'étude de géométrie de Trillion3D — quelle part de ses crates
reprendre telle quelle — est close par DEC-071.

Les questions O-1 à O-17 sont closes : chacune est devenue une décision
ci-dessus (O-16 avait été fermée par DEC-054, remplacée depuis par DEC-060 ; O-3 l'est par
DEC-170 pour la navigation et l'IA, DEC-182 pour le séquenceur, DEC-139 pour les autres
sujets ; O-17 par DEC-185). Les numéros ne sont pas réutilisés.

## Comment ajouter une décision

Une ligne dans la table adéquate, avec l'effet sur les documents. Si la décision amende
le brief, l'indiquer aussi en tête de `docs/regles/00-brief.md` et corriger les règles
concernées. Une question tranchée quitte la table des questions ouvertes et devient une
décision.

## DEC-312 — editeur-reglages.md validé ; designs du rendu lancés ; mesure de nuit (2026-12-11)

Questionnaire du conducteur au mainteneur, le 2026-12-11 vers 1 h 30, quatre questions, réponses : (1) `editeur-reglages.md` : « Validé, on code (Recommandé) » ; (2) les designs du rendu : « Oui, render-graph d'abord (Recommandé) » — un architecte écrit `render-graph.md`, puis `shaders-et-pipelines.md` et `renderer.md` l'un après l'autre, chacun soumis à sa porte, aucun code avant validation ; (3) `P1-audit-macros` : « Pause la nuit pour mesurer (Recommandé) » — une nuit, le conducteur arrête les agents environ une heure, lance la mesure C-1 au calme, puis relance tout ; (4) `interface-de-jeu.md` et `mires.md` : « Résumé de chacun (Recommandé) » — une page simple par design, avec ce qu'il débloque, avant sa décision.

## DEC-313 — Toujours vérifier la meilleure technique sur internet (2026-12-11)

Mots du mainteneur, le 2026-12-11 : « tu verifie bien sur internet qu'on utilise tjr les meilleurs technique ca doit etre une regles tjr verifier pour faire plus performant optimiser ». Écrit dans `docs/regles/03-techniques-de-pointe.md`, section « Toujours vérifier sur internet ». Complète DEC-140 (l'étude de recherche avant un système) : la vérification se refait à chaque design, amendement de méthode et lot qui écrit un algorithme, pas seulement une fois par système.

## DEC-314 — render-graph.md validé (2026-12-11)

Questionnaire du conducteur au mainteneur, le 2026-12-11 vers 2 h, après la conformité du design et la vérification de l'état de l'art sur le web (DEC-313), corrigées par l'architecte (`c29b9faa1`) : (1) « Oui, avec des ancres (Recommandé) » ; (2) « Commune, puis mesurée (Recommandé) » ; (3) « Table mesurée par carte (Recommandé) » ; (4) « Validé (Recommandé) » : le code attend la porte de P1 (il n'a pas mis `graphe-L1` sur le chemin de la vue 3D). Ensuite : `shaders-et-pipelines.md`, puis `renderer.md` (DEC-312).

## DEC-315 — questionnaire du 2026-12-12

Posé par l'agent qui conduit au retour du mainteneur (« fais un questionnaire »), huit questions, chacune avec la recommandation en premier ; le mainteneur a pris la recommandation partout.

1. Calibreur : « Oui, valider » — `mires.md` amendement 1 validé ; `lot/composants-calibreur` (trois composants de `t3dd_controls`) fusionné après reprise de `develop` et contrôle complet.
2. Reprise d'un travail : « Oui, accepter » — `commandes.md` amendement 75 validé (DEC-264 : changement de promesse décidé par le mainteneur) ; `lot/commandes-reprise-une-place` fusionné après contrôle.
3. Rangement des événements : « Oui, accepter » — B1 : ranger au retour de chaque lot plutôt qu'à intervalle (environ 820 réveils par seconde évités) ; `core.md` 66, `frame.md` 48, `reglages.md` 44, `commandes.md` 78 validés ; `lot/conducteur-rangeur` fusionné après contrôle.
4. Mesure C-1 de `P1-audit-macros` : « Créneau calme » — le mainteneur arrête Docker et le moteur web au moment qu'il choisit ; l'agent qui conduit met ses agents en pause, mesure, puis fusionne si la mesure est bonne.
5. Numéro de programme réemployé : « Vérifier l'heure » — un petit lot d'outillage : avant d'arrêter un programme, l'outil vérifie son heure de départ.
6. Réglages que l'éditeur n'applique pas : « Grisés, visibles », avec la phrase qui dit pourquoi.
7. Réglages `dev.*` : « Page Développement » — une page à part de la fenêtre Réglages, sous les autres (règle : tout réglage du moteur apparaît dans l'éditeur).
8. Nom de la commande de copie : « Ajouter copy » — le verbe `copy` entre dans la grammaire des commandes par amendement ; la commande devient `editor.setting.copy_name`.

## DEC-316 — le moteur 3D dans l'éditeur au plus vite (2026-12-13)

Après l'ordre « je veux que tu priorise le codage » et la question « je veux voir le moteur 3D moi dans l'editeur », l'agent qui conduit a expliqué que le rendu 3D (P3) n'a pas de design et que la vue de l'éditeur est dessinée par l'éditeur lui-même, puis a posé un questionnaire : (1) ouvrir P3 tout de suite (recommandé) ; (2) d'abord la mire du moteur dans l'éditeur ; (3) garder l'ordre du plan. Réponse du mainteneur : « fais les 1 et le 2 il doit y avoir un agent pour l'editor et un pour le moteur ».

1. P3 s'ouvre pendant la fin de P1, sur le modèle de DEC-240 : l'architecte écrit `renderer.md` d'après `P3-renderer.md`, ses specs et ses études verrouillées (DEC-150), et le découpe pour qu'un premier lot rende tôt une image 3D sur Metal. Son code attend la porte STOP-design (validation du mainteneur), pas la porte de P1.
2. La mire du moteur dans l'éditeur passe par les temps 0, 1 et 2 du calibreur (`mires.md` amendement 1, validé par DEC-315) : l'image d'essai du backend de référence, puis la même rendue par Metal, dans un volet de l'éditeur.
3. Places : un agent sur l'éditeur, les autres sur le moteur, trois au plus (ordre du 2026-12-04).

## DEC-317 — la nuit du 2026-12-13 (2026-12-13)

Le mainteneur : « je te laisse la nuit pour gerer tout cela en priorité si tu as des question utilise un questionnaire car tu pourra pas me demander cette nuit ». Questionnaire de l'agent qui conduit, trois questions, la recommandation prise partout :

1. Design du rendu : « Oui, valide-le toi-même » — l'agent qui conduit valide `renderer.md` après trois relectures de conformité, consigne chaque choix dans `docs/specs/000-etudes/suivi/ETAT.md`, et le premier lot (la première image 3D) part dans la nuit. Le mainteneur relit le design à son retour et peut changer ce qui ne lui va pas.
2. Agents : « 5 pour la nuit » — un pour l'éditeur, les autres pour le moteur et les relectures (remplace pour la nuit les trois de l'ordre du 2026-12-04).
3. Téléchargements : « Oui, si licence permise » — seulement les licences de la liste blanche de `deny.toml`, version épinglée, la raison écrite dans le design ; la liste est montrée au mainteneur à son retour.
## DEC-318 — le matin du 2026-12-14 (2026-12-14)

Le mainteneur : « fais moi un questionnaire si tu att des reponse de ma part ». Questionnaire de l'agent qui conduit, quatre questions, la recommandation prise partout :

1. Porte de P1 pour les lots du chemin de la première image 3D (`renderer.md` question 10) : « Oui, fusionner » — `graphe-L1`, `frame-graphe-remplace`, `graphe-sortie`, `present-consommateurs`, `gpu-L5`, `gpu-L7` et les lots des shaders se fusionnent dès leur relecture complète, leur conformité et leur contrôle complet, avant la porte de P1, comme la première fenêtre (DEC-258). La porte de P1 elle-même reste au mainteneur.
2. Tonalité par défaut (`renderer.md` question 12, P-R3) : « Neutre » — la passe finale garde la couleur de l'asset et adoucit seulement les hautes lumières ; le rendu « film » reste un réglage du projet.
3. `shaders-et-pipelines.md` : « Je délègue » — l'agent qui conduit le valide lui-même après trois relectures de conformité, chaque choix consigné, comme `renderer.md` (DEC-317).
4. `--open` et `--snapshot` de l'éditeur (`editeur.md` amendement 21) : « Oui, utiles à tous » — elles restent dans l'éditeur livré.

## DEC-321 — les vrais fichiers dans l'éditeur, avancés (2026-12-15)

Question du mainteneur : « coté editor la parti gestion de fichiers, save ..... on en est ou en gros on va pouvoir commencer quand a pouvoir travailler avec l'app ? meme si le moteur avance en parallele ? ». Constat : l'éditeur n'ouvre ni n'enregistre aucun fichier (documents d'exemple, `sample_data`) ; le moteur enregistre et recharge une scène (`scene-L7`, `save_reload_gives_same_world`) ; le pas 11 d'`editeur.md` (document de scène) venait après les pas 3 à 10, le pas 10 attendant le rendu (P3). Questionnaire du 2026-12-15, réponse : « Avancer les fichiers maintenant (Recommandé) ».

Effet : la partie « document de scène » du pas 11 (ouvrir un projet du disque, lister et ouvrir ses scènes, éditer, enregistrer avec l'état modifié, recharger) passe devant les pas 3 à 10, sur la vue provisoire ; elle part comme lot de l'éditeur dès la grille fusionnée (un seul agent sur l'éditeur). La sélection par la carte, les manipulateurs et l'inspecteur tiré de la réflexion gardent leur place au pas 11. Le lot suit la spec `editeur.md` (19.9 le document de scène, 20.5) et le design `editeur.md` ; un amendement dit ce qu'il avance, sans retirer de promesse (DEC-264).


