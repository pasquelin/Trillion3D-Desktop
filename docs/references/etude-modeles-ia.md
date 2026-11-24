# Audit : comment AI Desktop Studio (ADS) télécharge et fait tourner des modèles d'IA, et ce qu'on peut en reprendre dans Trillion3D Desktop

Lecture seule. Rien n'a été modifié, téléchargé ou lancé. Le dossier `secret` d'ADS n'a pas été ouvert ; aucun secret, clé ou jeton n'a été croisé dans les fichiers lus.

Chemins : `ADS:` désigne la racine du dépôt d'AI Desktop Studio, l'application du mainteneur ; `T3DD:` celle de ce dépôt.

**Décisions prises depuis (DEC-135, questionnaire du 2026-11-18).** Le mainteneur a tranché autrement sur un point : les licences des poids sont l'affaire de la personne qui télécharge, l'éditeur n'en livre aucun et son catalogue montre honnêtement licence, source et provenance. La « règle de licence stricte » recommandée ci-dessous ne s'applique donc pas aux poids. Le reste (chantier P8c à part, algorithme d'abord pour le squelette, banc de préparation pour l'exécution) suit les recommandations. Make-It-Animatable, « refusé » ou « écarté » ci-dessous, entre au catalogue à la demande du mainteneur, avec sa provenance affichée ; ses fichiers pickle passent par un lecteur restreint (DEC-135).
Marques : [lu] = lu dans un fichier ; [mesuré par ADS] = chiffre écrit par ADS dans ses rapports, pas refait ici ; [non vérifié] = de ma connaissance, à vérifier dans le design.

---

## En trois phrases

1. ADS a un vrai système complet : un catalogue en fichier JSON livré avec l'application (44 modèles), un téléchargeur qui reprend après une coupure et vérifie chaque fichier par empreinte SHA-256, un test « ce modèle tient-il sur cette machine ? », un chargement et un déchargement automatiques en mémoire, et tout est pilotable par une action MCP. C'est bien fait et on peut en reprendre les idées.
2. Mais ADS fait tourner ses modèles avec du Python/PyTorch (images, 3D, squelette) et llama-cpp (texte). Pour la 3D, ADS n'a **pas de modèle de reciblage** (le reciblage d'ADS est un algorithme classique), **un seul modèle de squelette** (Make-It-Animatable, licence douteuse), **un modèle de mouvement bloqué** (Kimodo) et **aucun modèle de segmentation de maillage**.
3. Dans Trillion3D Desktop, ce serait un outil de l'éditeur seulement, dans un process séparé, avec une règle de licence stricte. Pour le squelette et les poids de peau, un algorithme classique d'abord (rapide, aucun poids à télécharger, aucun litige) ; le modèle d'IA vient après et seulement s'il bat l'algorithme à la mesure.

---

# PARTIE 1 : ce que fait ADS

## 1. Le catalogue

**Où est la liste.** Dans un fichier JSON livré dans l'application, donc versionné avec le programme : `ADS: src/shared/domain/localModels.json` (5537 lignes, 44 entrées, rangées par « rôle » : `assistant` ligne 38, `image/txt2img` 168, `3d/img23d` 3096, `3d/rig` 5250, `code/txt2code` 5316, `embedding` 5374, `3d/motion` 5408). Il est lu par `ADS: src/main/ai/catalogue.ts:19-66`, trié du plus léger au plus lourd (`catalogue.ts:82-86`). Le modèle de dictée vocale vient d'un autre fichier (`ADS: src/shared/domain/dictation.ts`).

Il n'y a **pas de serveur de catalogue**. Le type de provenance prévoit un « rang 2 » (catalogue servi par un point d'accès) mais le code dit « None exists today » (`ADS: src/shared/domain/localModel.ts:35-43`). Trois rangs : 1 = livré avec l'appli ; 2 = serveur (n'existe pas) ; 3 = fichier de la personne (action explicite).

**Comment la liste est fabriquée.** Le script `ADS: scripts/pin-models.mjs:1-80` lit l'API de Hugging Face (la liste des fichiers d'un dépôt donne déjà la taille exacte et le SHA-256 des gros fichiers) et écrit dans le JSON : adresse épinglée à un commit (`/resolve/<commit>/…`, jamais `/main/`), taille, SHA-256. Rien n'est tapé à la main. Raison écrite : `/resolve/main/` est mutable, quelqu'un peut changer le fichier derrière la même adresse (`localModel.ts:52-56`).

**Ce que chaque entrée dit** (`ADS: localModel.ts:80-197`) : identifiant, nom, format (`safetensors | gguf | onnx | pickle`), chargeur (`llamacpp | onnx-runtime | diffusers | plugin | ollama | sherpa-onnx`), licence (identifiant SPDX) et lien, source, liste de fichiers (adresse, octets, SHA-256, commit), octets sur disque, **réservation mémoire** une fois chargé (annoncée par l'éditeur du modèle, pas mesurée), fenêtre de contexte, état de licence (`commercial | non-commercial | restricted | unsupported-region`), état d'exécution, état de distribution (`public | blocked`), « exige CUDA », date, vignette.

**Les 44 modèles** (taille = octets sur disque ; licence = telle que notée dans le JSON) :

| Usage | Modèles (format, taille, licence) |
|---|---|
| Assistant texte (LLM) | Qwen2.5 Instruct en GGUF Q4_K_M : 0,5 B (0,49 Go), 1,5 B (1,12 Go), 7 B (4,68 Go), 14 B (8,99 Go) ; tous Apache-2.0 |
| Code | Qwen2.5-Coder 1,5 B (1,12 Go) et 7 B (4,68 Go), GGUF, Apache-2.0 |
| Recherche par le sens (embedding) | EmbeddingGemma 300 M Q8 GGUF, 0,33 Go, licence « other » (termes Gemma), état `restricted` |
| Détourage / sélection d'image | EfficientSAM-Ti, 2 fichiers ONNX, 41 Mo, Apache-2.0 |
| Image | SSD-1B 4,47 Go, Sana 600 M 7,7 Go, Sana 1,6 B 9,73 Go, Sana 1.5 9,73 Go, Qwen-Image 57,7 Go (tous Apache-2.0, safetensors) ; ControlNet Canny 5 Go, IP-Adapter 4,4 Go ; Qwen-Image-Edit 57,7 Go |
| Vidéo | CogVideoX-2B 13,8 Go, Wan 2.1 1,3 B 28,9 Go, Wan 2.2 5 B 34,2 Go, Mochi 133,5 Go, Wan 2.1 I2V 14 B 90,1 Go (Apache-2.0) |
| Son | ACE-Step 1.5 XL (3 variantes, ~11,5 Go, MIT) ; MMAudio small/medium/large (3,2 à 6,7 Go, **CC-BY-NC-4.0, non commercial**) |
| Image vers 3D | TripoSR (MIT, `.ckpt` pickle, 1,68 Go), Shap-E (MIT), TRELLIS.2 4B (MIT, 16,2 Go, **CUDA seulement**), TripoSG (MIT, CUDA), InstantMesh (Apache-2.0, `restricted`, CUDA), CraftsMan3D (**OpenRAIL-M**, CUDA), LGM (MIT, `restricted`, CUDA), TRELLIS texte/image (MIT, CUDA) |
| Panoramas (skybox) | Diffusion360 (Apache-2.0), PanFusion / MVDiffusion / UniPano (licence « other », `restricted`), GenEx (CC-BY-4.0, 33,7 Go) |
| **Squelette** | Make-It-Animatable (voir §2) |
| **Mouvement** | Kimodo SOMA (voir §2) |
| Dictée vocale | Parakeet TDT 0,6 B (ONNX int8, ~640 Mo, CC-BY-4.0) |

Tailles de `diskBytes` : calculées sur le JSON. Les 57 à 133 Go montrent que le disque est un vrai sujet.

## 2. Les modèles pour la 3D, de bout en bout

**Squelette automatique : Make-It-Animatable (MIA).** `ADS: localModels.json:5250-5314`. 5 fichiers `.pth` (formats « pickle »), 2,33 Go, licence déclarée Apache-2.0 mais état `restricted`. Réservation mémoire : 4,3 Go.
- Entrée : un maillage humanoïde (positions, triangles, découpe par primitive, options doigts détaillés/simplifiés, normales, post-traitement des poids) : `ADS: src/main/ai/autoRigHandlers.ts:10-83` (le renderer envoie des tableaux binaires, contrôlés : nombre fini, indices valides, partition complète, budget d'octets).
- Calcul : le process principal écrit les tableaux dans un dossier temporaire, appelle la tâche `auto-rig` du moteur Python (`ADS: src/main/ai/autoRigHost.ts:61-90, 110-126`), qui fait tourner le réseau (`ADS: engine/src/aidesktopstudio_engine/autorig/make_it_animatable.py`, 453 lignes). Pas de Blender.
- Sortie : 52 articulations nommées façon Mixamo (`JOINT_NAMES`, hiérarchie `PARENTS`), têtes et queues d'os, **poids de peau** (sommets × articulations, en `float32`), pose de repos. Relue avec des contrôles stricts : manifeste validé par un schéma, taille exacte attendue, lecture sans suivre les liens symboliques (`O_NOFOLLOW`), plafond de taille (`autoRigHost.ts:149-228`).
- Ce que l'application en fait : elle applique le squelette et les poids au personnage ouvert, en une transaction annulable (« Undo/Redo sans nouvelle inférence ») : `ADS: docs/fr/audits/rig-integration-fix/RAPPORT.md:105-120`.
- Mesures [mesuré par ADS], M2 Max 96 Go, Metal : maillage de 11 000 sommets : 4,6 s à froid, 1,3 s à chaud ; maillage de 716 000 sommets : 14,5 s / 5,4 s ; crête de mémoire 1,3 à 2 Go ; 99 % de la mémoire Metal rendue au déchargement (`ADS: docs/fr/audits/mia-phase5/RAPPORT.md:84-105`). Seul le M2 Max a été testé.
- **Verdict d'ADS : « GO WITH BLOCKERS »**, fonction à garder expérimentale, `restricted` : pas de certificat de signature, autres puces non testées, et surtout **« LEGAL READY : non »** (`mia-phase5/RAPPORT.md:8-18`). Raison : les poids sont déclarés Apache-2.0 mais entraînés sur Mixamo ; depuis juin 2021 Adobe interdit d'utiliser le contenu Mixamo pour entraîner des modèles (`ADS: docs/fr/audits/mia-user-download-licence/RAPPORT.md`). ADS a rédigé un courriel aux auteurs, **personne n'a été contacté**.
- Humanoïde seulement.

**Mouvement : Kimodo SOMA.** `ADS: localModels.json:5408-` ; code `ADS: engine/src/aidesktopstudio_engine/motion/plugin.py`. Texte vers mouvement sur squelette humanoïde de 30 articulations, sortie en GLB. Licence NVIDIA Open Model, **et** il faut en plus les poids Llama 3 8B comme encodeur de texte (la personne les fournit elle-même) : état `restricted` + `distributionStatus: blocked`, distribution `user-import` ; l'import demande un accord de licence explicite (`ADS: src/main/ai/ownMotionModel.ts:41-46`). Réservation : 19 Go ; CPU ou CUDA (pas de Metal). Donc inutilisable pour nous.

**Reciblage d'animation : AUCUN modèle d'IA.** Le « Retarget » d'ADS est un algorithme classique : une table « nom d'os vers rôle humanoïde » (`ADS: src/shared/domain/skeletonProfile.ts:8-27`), une pose de repos, des corrections mémorisées par signature de squelette, un calcul sur un worker GPU, un export GLB (`ADS: src/renderer/src/features/retarget/`). Aucun poids n'est téléchargé pour cela.

**Pose, segmentation de maillage : rien.** La seule « sélection intelligente » est EfficientSAM (image 2D, ONNX, 41 Mo), pour détourer ou sélectionner dans une image (`ADS: src/main/ai/smartSelectionHost.ts`). Rien pour segmenter un maillage 3D.

**Autres modèles 3D d'ADS** : image vers maillage (TripoSR, Shap-E ; TRELLIS, TripoSG, InstantMesh, CraftsMan, LGM ne tournent que sur carte NVIDIA/CUDA, donc pas sur notre machine de référence).

## 3. Le téléchargement

**Source.** Hugging Face directement, jamais un serveur d'ADS. Chaque adresse est du type `https://huggingface.co/<dépôt>/resolve/<commit>/<fichier>`. ADS ne redistribue rien (« the studio REDISTRIBUTES none of them », `localModel.ts:290-297`). Le téléchargement passe par la pile réseau d'Electron (`net.fetch`), donc le proxy du système est respecté (`ADS: src/main/ai/modelStore.ts:55-79`).

**Reprise après coupure** (`ADS: src/main/ai/modelInstall.ts:196-244`) :
- Chaque fichier s'écrit dans `<nom>.part`. À la relance, ADS demande `Range: bytes=<déjà reçu>-` (`modelStore.ts:67-70`).
- Si le serveur répond 206, on ajoute à la suite ; s'il répond 200 (a ignoré le Range), le `.part` est jeté et on recommence (`modelInstall.ts:216-219`). Un `.part` aussi long que le fichier attendu n'est pas un point de reprise (`:209-212`).
- Un fichier déjà complet (bonne taille) est sauté (`:261-268`). Un fichier au nom final avec une mauvaise taille est supprimé (`:270-273`).
- La coupure réseau est reconnue par des marques (`net::ERR_`, `ECONNRESET`, `ETIMEDOUT`…) et devient `NetworkInterrupted` ; le `.part` reste (`:81-104`).
- Le calcul SHA-256 se fait au fil du flux (pas de relecture finale) ; à la reprise, le début déjà écrit est relu pour reprendre le calcul (`:128-145, 220`). Fichiers pris un par un, sur une seule connexion, volontairement (`:246-252`).

**Intégrité.** SHA-256 de chaque fichier comparé à celui du manifeste ; si faux, le `.part` est supprimé (pas de reprise sur du corrompu) et l'erreur `ChecksumMismatch` est levée (`:236-241`). Renommage atomique `.part` vers le nom final seulement après vérification (`:243`). **Pas de signature** du manifeste : il est livré avec le programme (le rang 1), l'ADR-20 le dit : « un digest authentifie des octets contre un manifeste, jamais un manifeste contre quelqu'un » (`ADS: docs/ci/adr/ADR-20-surface-de-confiance-des-poids.md`, section « Alternatives écartées »).
- **Trou à connaître** : une fois installé, le contrôle se limite à la **taille** des fichiers (`modelIsComplete`, `modelInstall.ts:287-317`), « re-hasher des centaines de Mo à chaque démarrage coûterait des secondes ». Un fichier altéré à la même taille passe. Et si un manifeste futur change de commit sans changer la taille, l'ancien fichier reste.

**Rangement.** `<userData>/models/` par défaut (`modelStore.ts:17-19`), réglable par la personne (réglage `dictation.modelFolder`, disque externe possible : `serviceLocalAi.ts:95-96`). Un fichier = `<dossier>/<nom du manifeste>` ; les modèles à dossier (diffusion, plugins) ont leur propre dossier `models/<id>/` avec sous-dossiers (`localModel.ts:440-442`, `serviceLocalAi.ts:99-101`). Un modèle qui sert plusieurs usages (texte vers image, image vers image, retouche) est **une seule entrée** : pas de téléchargement en double (`catalogue.ts:30-51`).

**Place disque.**
- Elle est **lue** (`statfs`, remontée jusqu'à un dossier existant : `ADS: src/main/ai/electronHardwarePort.ts:23-36`) et comparée à la taille du modèle : si le disque libre est plus petit, la carte du modèle affiche l'obstacle « disk » (`ADS: src/shared/domain/modelFit.ts:63-67`).
- Mais **ce n'est pas bloquant** : ADS a retiré la règle « pas de bouton Installer si la machine est jugée trop petite » ; « what a machine can hold is the person's call » (`modelFit.ts:120-127`). Je n'ai trouvé aucun contrôle de place au moment du téléchargement lui-même ni de gestion de disque plein en cours de route [lu : pas de `ENOSPC` dans `src/main`].
- Les bibliothèques Python se contrôlent sur le disque de l'interpréteur (`serviceLocalAi.ts:426-428`).

**Désinstaller / nettoyer.** `remove` (`ADS: src/main/ai/manager.ts:422-445`) : ne fait rien si le modèle travaille en ce moment ; un modèle « fourni par la personne » n'est que retiré de la liste, **le fichier de la personne n'est jamais effacé** (`localModel.ts:452-462`) ; sinon supprime les fichiers (`serviceLocalAi.ts:231-234` : un par un, ou le dossier entier pour un modèle à dossier). Il n'y a pas de « nettoyage du cache » dédié : un `.part` orphelin est **conservé exprès** pour pouvoir reprendre (`localModel.ts:240-241`), donc il peut rester sans limite de temps.

**Mises à jour.** Aucune sur le modèle en place. Un nouveau commit de modèle = un nouvel `localModels.json` dans la prochaine version d'ADS. Les mises à jour de l'application passent par le mécanisme d'auto-update d'ADS (`ADS: docs/fr/architecture.md` §« L'auto-update »).

**Accord de licence.** Le catalogue n'admet « commercial » que pour une liste stricte : MIT, Apache-2.0, BSD-2, BSD-3, CC-BY-4.0 (`localModel.ts:351-373`). Les autres sont proposés avec une « réserve affichée » (décision du 22/08 : la personne télécharge chez l'éditeur et répond de son usage, `localModel.ts:300-308, 360-367`). **Je n'ai pas trouvé** où l'interface affiche cette réserve (aucune lecture de `licenceStatus` dans `ADS: src/renderer`) [lu : à vérifier en lançant l'appli, ce que je ne fais pas]. Seul cas d'accord explicite : l'import Kimodo (`licencesAccepted`, `ownMotionModel.ts:41`). Une licence « unsupported-region » exclut le modèle complètement (`localModel.ts:413-418`). La licence voyage avec les poids : un script lit les manifestes pour écrire les notices (`ADS: scripts/collect-licences.mjs`, `THIRD-PARTY-NOTICES.md`).

**Sans réseau.**
- Téléchargement : pas de mode « hors ligne » dédié ; sans réseau, l'erreur réseau arrive et le `.part` attend.
- Inférence : modèles chargés avec `local_files_only=True` (`ADS: engine/.../diffusers_adapter.py:139,150`, `motion/plugin.py:91-109`, `plugin_adapter.py:171`). Un outil **prouve** qu'un modèle installé génère sans réseau : il remplace tous les points d'ouverture de socket de Python par des fonctions qui échouent et note chaque tentative (`ADS: engine/.../tools/check_offline.py:1-60`). Limite écrite : ne couvre pas un sous-process ni une bibliothèque native qui ouvre son propre socket.

## 4. L'exécution

**Quel moteur, quel langage, quel process.**
- **Texte (assistant, code, embeddings)** : llama-cpp, par le module Node `node-llama-cpp`, **dans le process principal d'Electron** (`ADS: src/main/ai/electronLlamaPort.ts:13-23, 33-172`). Importé paresseusement parce que charger ouvre le GPU. Un seul modèle tenu à la fois (`:17`). Contexte créé pour un tour puis détruit, le modèle reste (`:119-138`). Grammaire JSON forcée pour les réponses structurées (`:45-51, 115`).
- **Image, vidéo, son, 3D, squelette, mouvement** : un moteur **Python/PyTorch** (Python 3.12 embarqué, 684 Mo [mesuré par ADS], `ADS: engine/embedded-runtime.json`) lancé comme process enfant, **une « porte » = un process = un modèle** (`ADS: .agents/audits/pytorch-2026-09-08/RAPPORT.md:12-31`), une porte par type (image, vidéo, son, 3D, skybox ; le mouvement passe par la porte 3D : `localRuntimes.ts:23-36`). Parle au process principal par un protocole de messages (`pythonClient.ts`, `pythonProtocol.ts`).
- **ONNX** : EfficientSAM par ONNX Runtime dans le moteur Python (porte « selection »), Parakeet par sherpa-onnx dans un process utilitaire (`ADR-17`).
- **Ollama** : support d'un serveur Ollama externe (téléchargé ou déjà installé), liste découverte automatiquement (`serviceLocalAi.ts:275-327`, `localRuntimes.ts:208-211`).

**Choix selon la machine** (`ADS: src/shared/domain/modelFit.ts:48-76`, `src/main/ai/hardwareProbe.ts`, `electronHardwarePort.ts`) : pour chaque modèle, un verdict dans cet ordre : licence/format refusés ; moteur non disponible ; CUDA requis et pas de carte NVIDIA ; moteur qui ne répond pas ; place disque insuffisante ; mémoire (`réservation > mémoire disponible` : « insufficient-memory ») ; au-delà des 2/3 de la mémoire : « slow » (lent mais ça marche). La mémoire disponible vient du **moteur d'inférence** lui-même quand il répond (`getVramState` de llama-cpp), car sur Apple Silicon `os.freemem()` sous-estime d'environ 2 Go sur 31 [mesuré par ADS : `hardwareProbe.ts:28-35, 160-176`]. Mémoire unifiée détectée (Apple Silicon = un seul « pot » pour processeur et carte, `hardwareProbe.ts:107-121`). Le budget : 3/4 de la mémoire totale, moins 2 Go de marge, moins 475 Mo réservés à l'interface (`serviceLocalAi.ts:68-72`, `hardwareProbe.ts:186-210`). La puce est lue par `app.getGPUInfo` (nom du moteur de rendu, ex. « Apple M2 Max ») ; NVIDIA est reconnu par son identifiant de fabricant. Torch choisit `mps`, sinon `cuda`, sinon `cpu` (`ADS: engine/.../adapters/device.py:9-19`). Pas de CoreML, pas de MLX.

**Quantification.** Pas de réglage : elle est dans le fichier choisi par ADS. Le texte est en **Q4_K_M** (GGUF) ; EmbeddingGemma en Q8_0 ; les modèles d'image en fp16 ; Parakeet en int8. Aucune quantification n'est faite par l'application elle-même, et il n'y a qu'une quantification par modèle dans le catalogue. Défaut connu : le moteur Python charge toujours en `float16`, même sur CPU, où c'est lent ou échoue (`pytorch-2026-09-08/RAPPORT.md:100-116`).

**Chargement / déchargement** (`ADS: src/main/ai/manager.ts:224-366`) :
- Chargement : refuse si le modèle n'est pas admis ; vérifie la mémoire (`admit`) ; si besoin libère d'abord les « portes » inactives, la moins récemment utilisée d'abord (`admission.ts:86-117`) ; vérifie que les fichiers sont complets (taille) ; charge avec progression et annulation.
- Déchargement automatique après **10 minutes** d'inactivité (`managerHelpers.ts:25`, réglage `idleUnloadMinutes`) ; on tue alors le process de la porte (« Killing the door returns its tensors AND the 208 MB an unload never gave back », `manager.ts:229`). Un modèle « en cours de travail » n'est jamais libéré (`hold`, `manager.ts:270-282`).
- Le contrat mémoire (ADR-19) : un seul « pot » de mémoire, aucune soustraction faite à la main d'une lecture ancienne (on redemande une lecture fraîche avant chaque admission, `manager.ts:283-292`).

**Partage de la mémoire avec le reste de l'application.** Le rendu 3D de l'interface prend sur le même pot (mémoire unifiée) : ADS en tient compte par la réserve fixe de 475 Mo, et son rapport note que sur Mac « le visualiseur dessine dans le même pot et aucun compteur du moteur ne le voit » (`electronHardwarePort`/`device.py:55-62`). Chaque process Python gardé coûte 33 Mo sans torch, 208 Mo avec, ~680 Mo avec les bibliothèques d'image [mesuré par ADS].

## 5. Le pilotage

Oui, c'est pilotable, mais par **une seule action à opérations**, pas une action par geste :
- Action MCP `ai.localState` (lecture de tout l'état : modèles, installation, mémoire, verdicts : `ADS: src/shared/domain/coreActions.ts:60-67`, handler `coreHandlers.ts` ligne ~335).
- Action MCP `ai.manageLocalRuntime` avec le champ `operation` : `choose`, `install`, `cancelInstall`, `remove`, `load`, `cancelLoad`, `unload`, `readEngine`, `installEngine`, `cancelEngineInstall`, `installRuntime`, `cancelRuntimeInstall` (`ADS: src/renderer/src/features/assistant/coreHandlers.ts:299-331`, déclaration `coreActions.ts:69-`). Le paramètre `localId` désigne le modèle.
- Côté fenêtre : canaux IPC `aiInstall`, `aiRemove`, `aiLoad`, `aiUnload`, `aiCancelInstall`… (`ADS: src/main/ai/handlers.ts:20-64`), avec validation des entrées (`validation.ts`).
- Pas de terminal ni d'UTCP (ADS n'a que MCP). La règle d'ADS : une action ajoutée au registre MCP doit avoir ses scénarios de banc dans la même livraison (`ADS: .agents/rules/mcp.md`).
- Réglages : modèle choisi par rôle (application, ou projet qui l'emporte) ; dossier des modèles ; délai de déchargement ; budget mémoire en dur dans `serviceLocalAi.ts:68-72` (**en dur, pas réglable**).

## 6. Ce qu'ADS a appris (à ne pas refaire)

Tiré de `ADS: docs/ci/adr/ADR-17…23`, `docs/fr/audits/`, `.agents/audits/pytorch-2026-09-08/RAPPORT.md`, et des commentaires du code.
1. **Le format est une surface d'attaque.** Un fichier « pickle » (.pt/.bin/.ckpt/.pth) exécute du code à la lecture ; safetensors et GGUF non (`localModel.ts:244-284`). ADS n'admet que les couples (format, chargeur) dont le chargeur ne peut pas exécuter de code du fichier. Mesuré par ADS le 22/08 : `trust_remote_code=False` **ne suffit pas** : un `.py` posé à côté des poids est exécuté sans rien demander ; d'où la liste des extensions interdites dans un manifeste (`.py .pyc .pyd .pyw .so .dylib .dll`, `localModel.ts:386-404`). Exception d'ADS : `plugin` lit du pickle avec `weights_only=True` (MIA, TripoSR, CraftsMan, InstantMesh).
2. **ONNX** : sur ONNX Runtime 1.27.1, un graphe seul ne peut pas faire charger de code natif [mesuré par ADS le 21/08, ADR-20 amendement]. Mais un `.fst` (sherpa) peut le faire via `dlopen`. Un format sûr dans un chargeur peut être dangereux dans un autre.
3. **Un graphe de nœuds (ComfyUI, InvokeAI) exécute du code venu d'ailleurs** de quatre façons mesurées ; ADS ne les installe donc jamais pour la personne (ADR-20 §C).
4. **Un digest n'est pas une licence** : un manifeste déclare UNE licence pour un paquet qui peut en contenir plusieurs (Sana : Apache-2.0, mais son encodeur de texte est Gemma, `localModel.ts:346-349`).
5. **La licence déclarée sur Hugging Face n'est pas la licence réelle** : cas MIA/Mixamo ci-dessus. Pour un miroir tiers, la licence qui compte est celle de l'amont (champ `upstream`, `localModel.ts:57-62`).
6. **Mémoire** : `os.freemem()` mentait de 2 Go sur Mac ; la lecture du moteur d'inférence vaut mieux. Une réservation est un plancher, jamais un pic mesuré. Une « porte » Python gardée vivante garde son coût d'import ; la tuer rend tout.
7. **Bugs ou limites connus d'ADS** (audit du 8 septembre) : le moteur Python ne borne pas ses threads (`OMP_NUM_THREADS` jamais posé) ; l'admission mémoire des modèles PyTorch dépend de llama-cpp (sans lui, aucune admission ne se fait) ; l'installation pip des bibliothèques peut remplacer le torch signé ; `sys.path.insert(0, vendor)` s'applique à toutes les portes (`pytorch-2026-09-08/RAPPORT.md:60-160`).
8. **Les mêmes fichiers sont nommés plusieurs fois** : `ModelFile` demande de ne jamais écrire un nom deux fois (rôle `encoder`, `tokens`).
9. **Un chargement doit passer par le gestionnaire** pour ne pas créer de poids hors du cycle de déchargement (`llamaRuntime.ts:39`).
10. **Dépendances lourdes** : le moteur Python embarqué pèse 650 à 700 Mo dans l'appli ; torch CUDA ajouterait 2,6 Go, et l'index PyPI par défaut 5,6 Go sur Linux (`pytorch-2026-09-08/RAPPORT.md:118-135`).

---

# PARTIE 2 : ce qu'on peut faire dans Trillion3D Desktop

## 7. Ce qui est directement reprenable (et à quel prix)

| Idée d'ADS | À reprendre ? | Pourquoi / adaptation |
|---|---|---|
| Catalogue en fichier de données livré avec l'éditeur, adresses épinglées à un commit, taille et SHA-256 générés par un outil | **Oui** | Même philosophie que `t3dd_cook` (adressé par contenu). Générateur en Rust dans `xtask` (DEC-100 : tout outil en Rust). |
| Téléchargement dans `.part`, `Range`, SHA-256 au fil du flux, renommage atomique | **Oui** | Simple, éprouvé. Améliorations à mesurer (DEC-130) : plusieurs plages en parallèle sur le CDN ; ne pas relire tout le début à la reprise (garder des empreintes par morceaux dans un fichier à côté). |
| Liste blanche de couples (format, moteur), jamais « avec avertissement » | **Oui, plus stricte** | Nous n'avons pas Python : **GGUF et safetensors seulement** ; **pas de pickle du tout**. ONNX seulement après la même vérification que fait ADS sur le moteur choisi. |
| Interdiction de fichiers de code à côté des poids | **Oui** | Reprendre la liste d'extensions et ajouter les noms de bibliothèques natives. |
| Verdict « tient / lent / pas assez de mémoire / pas assez de disque » par modèle, lu sur la machine | **Oui** | Respecte DEC-105 (rien en dur : ADS a son budget 3/4, 2 Go, 475 Mo en dur ; nous : règle `auto` + réglages). |
| Mémoire lue par le moteur d'inférence, un seul pot sur Apple Silicon | **Oui** | Même constat sur la machine de référence M2 Max (`docs/regles/08`). |
| Admission avec libération du moins récemment utilisé | **Oui** | Idée à reprendre telle quelle ; ADS l'a codée en 118 lignes pures. |
| Décharger après X minutes | **Oui** | Réglage, pas 10 en dur. |
| Process séparé qu'on tue pour rendre la mémoire | **Oui** | Même leçon (208 Mo jamais rendus par un simple déchargement). |
| Une seule action MCP avec un champ `operation` | **Non** | PIL-1 : une action = une commande, nommée, typée. Voir §10. |
| Le moteur Python/PyTorch | **Non** | Règle « tout en Rust ». Et 700 Mo de runtime. |
| Ollama externe | **Non conseillé** | Dépendance extérieure à installer, process que nous ne maîtrisons pas (ADR-20 §C d'ADS dit la même chose pour les runtimes tiers). |
| Contrôle de taille seulement après installation | **À améliorer** | Garder l'empreinte du fichier (date + taille + empreinte sur demande « vérifier »). |
| Place disque non bloquante | **À améliorer** | Notre règle (DEC-131, disque limité) demande de refuser un téléchargement qui ne tient pas, de compter le `.part`, de gérer le disque plein. |

## 8. Les règles de Trillion3D Desktop passées une à une

| Règle | Ce que cela donne |
|---|---|
| Tout en Rust (`T3DD: docs/regles/04-stack-imposee.md:6-25`) | Pas de Python. Moteur d'inférence = bibliothèque Rust ou liaison vers une bibliothèque C/C++ **admise par la liste de la stack** (comme Jolt, meshoptimizer). Aucun Blueprint ni script. |
| Licences permissives (DEC-061, `T3DD: deny.toml:23-34`) | `deny.toml` ne liste que MIT, Apache-2.0 (+LLVM), BSD-2/3, ISC, Zlib, BSL-1.0, CC0, Unicode. **Pas de CC-BY-4.0** dans `deny.toml` (c'est une licence de données, `cargo-deny` ne juge que des crates) : une règle de licence **des poids** reste à écrire. Attention au piège connu : la racine de certificats `webpki-roots` est sous CDLA-Permissive-2.0, donc refusée (c'est ce que DEC-061 a coupé dans `quinn`) [non vérifié pour la pile HTTP : à contrôler avec `cargo deny`] ; il faudra utiliser le magasin de certificats du système. |
| Module au choix, absent du jeu livré (DEC-101, DEC-113) | Outil **d'éditeur**, jamais du jeu ; marque « développement seulement » (`core.md` Q9) ; la sortie « production » ne l'embarque pas. Un jeu n'embarque aucun poids. |
| Rien ne bloque une frame | Téléchargement, empreinte, chargement et inférence hors du fil de rendu, dans un process enfant à priorité basse (qualité de service de macOS : voir `core-taches-threads`). L'interface de l'éditeur ne fait qu'afficher une progression. |
| Toute action est une commande (PIL-1 à PIL-12, DEC-132) | Voir §10. |
| Tout est réglable (REG-1 à REG-13) | Voir §10 pour la liste des réglages. |
| Rien ne traîne (DEC-131) | Pas de téléchargement sans geste ; budget disque ; `.part` abandonnés purgés après un délai ; suppression d'un modèle en un geste avec l'espace rendu affiché ; pas de journal ni de sortie d'essai laissés. |
| Cœurs et mémoire lus sur la machine (DEC-105) | Nombre de threads d'inférence, mémoire allouable, plafond de téléchargements : règle `auto`. À dire dans le design : ce que ça donne sur 1 à 4 cœurs et sur une grosse machine. |
| Toujours la voie la plus performante (DEC-130) | Choix du moteur par un banc de préparation, comme `prep-ecs` et le banc physique de DEC-134. |
| Nos noms | Rien qui ressemble à `ModelRegistry`, `LocalRuntime`, « porte », `localModels`, `AutoRig`… Exemples de noms à nous : crates `t3dd_ml_catalog`, `t3dd_ml_fetch`, `t3dd_ml_store`, `t3dd_ml_run` (à décider au design). |
| `unsafe` (DEC-083, DEC-086) | Notre code n'en écrit pas. Une liaison C++ (llama-cpp, ONNX Runtime) est une dépendance, comme Jolt ; si on devait écrire des liaisons nous-mêmes, il faut le dossier DEC-083 (recherche sur le web, raisons, appels enveloppés) et l'inscription par l'agent qui conduit. |

## 9. Quel moteur d'inférence en Rust (à trancher par un banc, pas par moi)

Je n'ai rien téléchargé ni mesuré. Pistes [non vérifié, licences et versions à relever au design, DEC-102] :
- **candle** (Hugging Face, Rust pur, Apache-2.0/MIT, Metal) : lit GGUF et safetensors ; zéro C++.
- **llama-cpp par une liaison** (`llama-cpp-2` ou lancement du programme `llama-server` en process enfant) : le plus éprouvé pour le texte sur Mac ; C++ en dépendance. Le lancement en process enfant évite tout `unsafe` côté nous.
- **mistral.rs** (Rust, MIT, bâti sur candle) : GGUF, Metal.
- **ort** (ONNX Runtime) : pour des petits modèles ONNX (segmentation, embeddings) ; sa mise en place télécharge souvent une bibliothèque C++ à la compilation : à examiner contre la règle « stack imposée ».
- **tract**, **burn** : Rust pur, ONNX ; à comparer pour les petits modèles.
Banc proposé, dans l'esprit de DEC-134 : mêmes modèles (Qwen2.5 1,5 B et 7 B GGUF ; un petit ONNX), même machine, jetons par seconde, temps de chargement, pic mémoire, impact sur la fluidité d'une vue 3D qui tourne en même temps. **Le défaut provisoire que je recommande : process enfant, sans réseau, un modèle à la fois.**

## 10. Les pièces à construire

Une seule description, car tout est lié.

1. **Catalogue** (données) : fichier livré avec l'éditeur ; une entrée = modèle, usage, format, moteur, licence, fichiers (adresse, octets, SHA-256, commit), disque, mémoire annoncée. Générateur en `xtask`. Licence des poids vérifiée contre une liste de **poids** admis (voir question 2).
2. **Téléchargeur** : `.part`, reprise, empreinte au fil du flux, annulation, progression, plafond de débit, vérification de place avant et pendant, un seul téléchargement à la fois (mesuré) ; réseau coupé = état « en attente », jamais d'erreur bloquante. S'appuie sur les entrées/sorties asynchrones de `t3dd_io` (P4) plutôt que sur un second système.
3. **Stockage** : dossier réglable (par défaut dans le dossier de données de l'utilisateur, pas dans le projet) ; idée à mesurer : stockage **adressé par contenu** (nom = empreinte), comme le cook de `t3dd_cook`, ce qui évite les doublons entre deux modèles qui partagent un fichier ; liste de ce qui occupe l'espace ; suppression ; purge des `.part` anciens ; vérification complète à la demande.
4. **Exécution** : process enfant qui ne contient aucune connexion réseau (on peut le **prouver** par le graphe des crates, via `cargo xtask crate-graph`, bien mieux que le coupe-socket Python d'ADS), mémoire plafonnée, délai maximal, arrêt par `kill`. Chargement paresseux, un modèle à la fois au début, déchargement à l'inactivité, admission mémoire comme ADS.
5. **Commandes** (une action = une commande, DEC-132 aussi) : `ai.models.list`, `.info`, `.fit` (verdict machine), `.download`, `.cancel`, `.pause`, `.verify`, `.remove` (destructive : essai à blanc, confirmation d'une personne si c'est une IA qui l'a demandée, comme `commandes.md` Q4), `.load`, `.unload`, `.status`, et par usage : `ai.rig.suggest`, `ai.chat`, etc. Événements : progression, terminé, échec, chargé, déchargé. Découvrables par MCP, terminal et UTCP (PIL-2, PIL-7, PIL-11).
6. **Réglages** (REG-2 : nom, type, défaut, bornes, unité, description) : dossier des modèles ; budget disque (`auto`) ; téléchargements autorisés (oui/non : c'est le mode sans réseau) ; plafond de débit ; délai de déchargement ; threads d'inférence (`auto`) ; fraction de mémoire allouable (`auto`) ; adresse du catalogue ; délai de purge des `.part` ; confirmation au-dessus de X Go. Aucun nombre d'ADS repris tel quel (3/4, 2 Go, 475 Mo, 10 min).
7. **Interface de l'éditeur** (style de l'éditeur web, DEC-081) : un panneau « Modèles d'IA » : liste filtrée par usage, taille, licence, verdict de la machine, progression, bouton installer/supprimer, espace utilisé ; avertissement clair sur la licence de chaque poids. Elle ne fait qu'appeler les commandes (PIL-3).

## 11. Dans quel chantier cela entre

- **Aucun chantier existant ne l'accueille en entier.** P4 (assets) fait l'import et le cook, P6b l'animation (le plan nomme squelettes, **reciblage**, IK, ragdoll), P8 l'éditeur complet. Le sujet « infrastructure d'IA de l'éditeur » n'y est pas.
- **Proposition** : l'infrastructure (catalogue, téléchargeur, stockage, exécution, commandes, réglages, panneau) comme **un design et un petit chantier à part** (par exemple « modèles d'IA de l'éditeur »), placé **après P8** ou plus tôt si le mainteneur le veut, car elle réutilise `t3dd_io`/`t3dd_cook` (P4), les commandes (P1), les réglages (P1) et l'éditeur (P3b). Pour ne pas enchaîner deux chantiers (« Ne jamais » d'`AGENTS.md`), c'est le mainteneur qui place ce chantier, par une décision (comme DEC-063 l'a fait pour l'éditeur).
- **Les usages se branchent ensuite** : le squelette automatique et les poids de peau dans `animation.md` (P6b), qui prévoit déjà squelettes, reciblage et animation procédurale ; l'import-puis-rig dans `assets.md`/`t3dd_import` (P4) ; l'assistant dans l'éditeur (P8).
- **Rien à faire maintenant** : P1 est en cours (designs validés après leurs bancs). Ce qui peut se faire tout de suite sans casser le plan : inscrire une décision et une question ouverte ; prévoir dans `commandes.md`/`reglages.md` (déjà écrits) que ces commandes et réglages existeront.

## 12. Usages concrets pour un moteur 3D

| Usage | Ce que montre ADS | Ce que je recommande pour nous |
|---|---|---|
| **Squelette automatique + poids de peau** | MIA (humanoïde seulement, 2,3 Go, 1 à 15 s sur M2 Max, licence douteuse) | **D'abord un algorithme classique** (poids de peau par diffusion de chaleur ou distance géodésique sur le maillage, squelette humanoïde posé par détection de points clés) : zéro poids à télécharger, déterministe, plus rapide à froid (pas de chargement de 2,3 Go), sans litige. Le réseau neuronal ne vient que s'il bat l'algorithme sur des maillages réels à la mesure (DEC-130). **MIA exclu** tant que le litige Mixamo n'est pas levé par les auteurs. Et il faudrait de toute façon le convertir de pickle en safetensors (dérivé), puis le réimplémenter en Rust. |
| **Reciblage entre squelettes** | Aucun modèle : table nom d'os vers rôle humanoïde + pose de repos + corrections mémorisées | Idem, algorithme. Un petit LLM ou un modèle d'embedding peut **proposer** la table de correspondance pour un squelette aux noms bizarres, toujours relue par la personne et validée contre la topologie. Gain modeste, à ne faire qu'après l'algorithme. |
| **Poids de peau : retouche** | Rien | Possible plus tard : réseau léger de raffinement. |
| **Texte vers mouvement** | Kimodo : bloqué (NVIDIA + Llama 3) | Hors périmètre tant qu'aucun modèle de mouvement sous licence permissive n'est connu [non vérifié, à chercher au design]. |
| **Segmentation de maillage / sélection** | Rien en 3D ; EfficientSAM (Apache-2.0, 41 Mo, ONNX) en 2D | EfficientSAM peut aider à sélectionner dans une image de la vue (rendu + masque) puis reprojeter sur le maillage. Petit, rapide, licence admise : **bon premier modèle de test de l'infrastructure**. |
| **Assistant dans l'éditeur** | Qwen2.5 7 B/14 B GGUF, grammaire JSON, piloté par MCP | Très bien adapté à notre pilotage par commandes (PIL-4, DEC-132) : un petit LLM local qui appelle les commandes de l'éditeur. Licence Apache-2.0, 0,5 à 9 Go. À mesurer : réponse à froid, jetons/s. |
| **Aide au code de jeu en Rust** | Qwen2.5-Coder 1,5 B / 7 B | Utile, mais qualité en Rust non mesurée [non vérifié]. |
| **Textures, matériaux, panoramas** | Sana, SSD-1B, Diffusion360 (Apache-2.0) | Lourd (4 à 10 Go) et passe par la diffusion, à faire plus tard ; ni Rust mûr ni mesure. |
| **Génération de maillage depuis une image** | TripoSR (MIT, 1,7 Go) ; les meilleurs exigent CUDA | CUDA : **non mesurable sur notre machine** (`AGENTS.md` : seule la famille Apple est exécutable). Pas un premier choix. |
| **Recherche par le sens dans les assets / le manuel** | EmbeddingGemma (termes Gemma : refusé) | Un embedding sous licence MIT ou Apache-2.0 [non vérifié, à choisir au design], petit (100 à 300 Mo). |
| **Son** | MMAudio (non commercial) refusé ; ACE-Step (MIT, 11 Go) | Hors périmètre. |

## 13. Poids des modèles : licences d'ADS et verdict pour nous

Règle proposée (mainteneur : permissif seulement, y compris pour les poids) : MIT, Apache-2.0, BSD-2/3, ISC, Zlib, CC0 ; **CC-BY-4.0 à décider** (permissif mais demande une mention).

| Modèle d'ADS | Licence notée par ADS | Verdict |
|---|---|---|
| Qwen2.5 0,5 B, 1,5 B, 7 B, 14 B ; Qwen2.5-Coder 1,5 B, 7 B | Apache-2.0 | admis (**attention** : Qwen2.5 3 B et 72 B ne sont pas Apache-2.0 [non vérifié] ; n'ajouter que ceux dont la page dit Apache) |
| EfficientSAM-Ti | Apache-2.0 | admis |
| Sana, SSD-1B, Qwen-Image, Wan, CogVideoX, Mochi, Diffusion360 | Apache-2.0 | admis sur le papier. **Mais** Sana dépend d'un encodeur Gemma (`localModel.ts:346-349`) : à vérifier fichier par fichier |
| TripoSR, Shap-E, TRELLIS, TripoSG, ACE-Step | MIT | admis, mais CUDA seulement pour la plupart |
| InstantMesh, LGM | Apache-2.0 / MIT mais état `restricted` | **refusé**, doute chez ADS |
| CraftsMan3D | CreativeML **OpenRAIL-M** | **refusé** (restrictions d'usage) |
| MMAudio | CC-BY-**NC**-4.0 | **refusé** (non commercial) |
| Make-It-Animatable | Apache-2.0 déclarée, `restricted` (données Mixamo) | **refusé** pour l'instant |
| Kimodo SOMA (+ Llama 3 8B) | NVIDIA Open Model + licence Llama | **refusé** |
| EmbeddingGemma | termes Gemma, « other » | **refusé** |
| PanFusion, MVDiffusion, UniPano | « other », `restricted` | **refusé** |
| GenEx | CC-BY-4.0 | à décider (CC-BY, 33 Go, inutile pour nous) |
| Parakeet (dictée) | CC-BY-4.0 | à décider si la dictée intéresse |

Le conseil d'ADS lui-même : « un champ `license:` d'un tiers n'est pas une licence ; ce qui compte est celle de l'amont » (`localModel.ts:57-62`). Il faut lire la licence de chaque poids à la source avant d'inscrire un modèle, jamais se fier au résumé du catalogue d'ADS.

## 14. Les risques

| Risque | Gravité | Réponse proposée |
|---|---|---|
| **Taille** : 0,5 à 133 Go par modèle ; disque de la machine du mainteneur limité (DEC-131) | haute | budget disque réglable, refus avant de commencer si ça ne tient pas, affichage de la place, désinstallation en un geste, jamais de téléchargement automatique, confirmation au-delà d'un seuil réglable |
| **Licence des poids** (non commercial, OpenRAIL, Llama, Gemma, provenance douteuse comme Mixamo) | haute | liste stricte codée, catalogue vérifié à la main modèle par modèle, texte de licence affiché et enregistré avec le modèle, aucun modèle « blocked » installable |
| **Fichier téléchargé = entrée non fiable** (analyseur GGUF/safetensors ; ONNX) | haute | seulement GGUF et safetensors ; pas de pickle ; extensions de code interdites ; empreinte épinglée à un commit ; analyse bornée (taille d'en-tête, bornes de tenseurs) ; process enfant sans réseau, mémoire et temps plafonnés ; un défaut dans l'analyseur C++ reste possible (ADS le dit pour ONNX : « rien sur la corruption mémoire », ADR-20) |
| **Exécution de code venu d'ailleurs** (Python, pickle, opérateurs ONNX personnalisés, scripts à côté des poids) | haute | interdit par construction : aucun interpréteur, aucune bibliothèque chargée depuis le dossier des modèles |
| **Réseau** : coupures, HF indisponible, adresse qui change, proxy, certificats | moyenne | reprise, états « en attente », adresse épinglée à un commit, adresse de repli réglable, magasin de certificats du système ; mode sans réseau = réglage |
| **Manifeste non signé** | moyenne | livré avec l'éditeur (comme ADS) ; si un catalogue distant est un jour ajouté, il sera **signé** (clé publique dans l'éditeur) |
| **Intégrité après installation** (ADS ne vérifie que la taille) | moyenne | empreinte à la demande + contrôle rapide au chargement |
| **Fluidité de la vue 3D pendant une inférence** (même mémoire, même GPU) | haute | tâche ponctuelle déclenchée par la personne, priorité basse, admission mémoire, mesure de l'impact sur la vue (banc), pas pendant un Play |
| **Dépendances** : licences (CDLA/MPL/OpenSSL), taille, C++ | moyenne | `cargo deny` sur chaque ajout, relevé de licence de toute la chaîne au design (DEC-102) |
| **Machine de référence** : Apple seulement ; CUDA, Vulkan non exécutables | moyenne | dire « conçu sans être mesuré » pour tout ce qui n'est pas Metal (`AGENTS.md`) |
| **Qualité des résultats** (rig d'un réseau sur un maillage inhabituel ; hallucination d'un LLM) | moyenne | résultat toujours relu et annulable (transaction), jamais appliqué sans geste ; mesures sur un jeu de maillages réels |
| **Obsolescence** : les modèles changent vite, le catalogue vieillit | basse | catalogue en données, mises à jour avec l'éditeur |

## 15. Questions pour le mainteneur (chacune avec ma recommandation, en premier)

1. **Où vivent ces modèles ? Seulement dans l'éditeur, jamais dans le jeu livré ?**
   Recommandation : **oui, éditeur seulement**, avec la marque « développement seulement » de DEC-113 ; un jeu n'embarque aucun poids ni aucun code d'IA.
2. **Quelle règle de licence pour les poids ?**
   Recommandation : **liste stricte** (MIT, Apache-2.0, BSD, ISC, Zlib, CC0), **plus CC-BY-4.0 si tu l'acceptes** (il demande une mention). Refus de tout ce qui est non commercial, OpenRAIL, Llama, Gemma, « other », ou dont la provenance est douteuse. Cette règle complète DEC-061, qui ne parle que des bibliothèques.
3. **Squelette automatique : algorithme classique d'abord, modèle ensuite ?**
   Recommandation : **oui**. Algorithme classique en P6b (rapide, rien à télécharger) ; modèle d'IA seulement s'il le bat à la mesure. Make-It-Animatable écarté tant que le litige Mixamo n'est pas levé.
4. **Quel moteur pour faire tourner les modèles ?**
   Recommandation : un **banc de préparation** (comme DEC-134 pour la physique) entre candle, une liaison llama-cpp (ou son serveur en process enfant) et, pour de petits ONNX, une autre voie ; on garde le meilleur au-delà du bruit (DEC-130). En attendant : process enfant sans réseau.
5. **Dans quel chantier ?**
   Recommandation : **un petit chantier à part pour l'infrastructure**, placé après P8 (ou plus tôt si tu préfères), puis les usages rejoignent P6b (squelette, poids de peau, reciblage) et P8 (assistant). Je ne l'insérerais pas dans P4 ni P6b dont le périmètre est déjà fixé.
6. **Premier modèle de test de l'infrastructure ?**
   Recommandation : **Qwen2.5 1,5 B Instruct en GGUF Q4_K_M (1,12 Go, Apache-2.0)**, ou EfficientSAM-Ti (41 Mo, Apache-2.0) si on veut le plus petit. Il prouve téléchargement, empreinte, chargement, déchargement et commande de bout en bout sans litige de licence.
7. **Quel budget disque et quelle politique de téléchargement ?**
   Recommandation : **jamais de téléchargement sans un geste de la personne**, confirmation au-delà d'un seuil réglable, budget disque réglable (défaut `auto`), refus avant de commencer si ça ne tient pas, purge des morceaux abandonnés après un délai réglable.
8. **Un catalogue distant (mis à jour sans nouvelle version de l'éditeur) ou livré avec l'éditeur ?**
   Recommandation : **livré avec l'éditeur** au début, comme ADS. Si un catalogue distant devient utile, il sera signé.
9. **Permettre à la personne d'ajouter son propre modèle (rang 3 d'ADS) ?**
   Recommandation : **oui plus tard**, avec le même contrôle de format, une action explicite (jamais un clic sur « installer »), et une marque « non vérifié ». Pas dans la première version.
10. **Un assistant LLM dans l'éditeur qui pilote les commandes (MCP) ?**
    Recommandation : **oui comme usage de la deuxième étape** : c'est l'usage qui colle le mieux à PIL-4 et DEC-132. Toute action destructrice demandée par lui passe par une confirmation d'une personne (`commandes.md` Q4).
11. **Mesures acceptables pour dire qu'un modèle « marche » ?**
    Recommandation : un banc par modèle (temps de chargement à froid, jetons/s ou secondes par maillage, pic mémoire, impact sur le temps d'image de la vue 3D), sur la machine de référence, avec la commande et le commit (règle `AGENTS.md`). Tout ce qui est CUDA est écrit « conçu sans être mesuré ».

---

## Références rapides (fichiers lus)

ADS : `AGENTS.md`, `llms.txt`, `src/shared/domain/localModels.json`, `localModel.ts`, `modelFit.ts`, `src/main/ai/{catalogue,modelInstall,modelStore,manager,admission,hardwareProbe,electronHardwarePort,electronLlamaPort,llamaRuntime,localRuntimes,autoRigHost,autoRigHandlers,ownMotionModel,handlers}.ts`, `src/main/serviceLocalAi.ts`, `src/renderer/src/features/assistant/coreHandlers.ts`, `src/shared/domain/coreActions.ts`, `scripts/pin-models.mjs`, `engine/src/aidesktopstudio_engine/{autorig,motion,adapters,tools}`, `engine/embedded-runtime.json`, `docs/ci/adr/ADR-17…23`, `docs/fr/audits/{mia-phase5,mia-user-download-licence,rig-integration-fix}`, `.agents/audits/pytorch-2026-09-08/RAPPORT.md`, `.agents/rules/mcp.md`.

T3DD : `AGENTS.md`, `CLAUDE.md`, `deny.toml`, `docs/plan/{decisions (DEC-060, 061, 083, 086, 101, 105, 113, 130, 131, 132, 133, 134), P4-assets, P6b-animation-audio-interface, P8-editeur, ETAT}.md`, `docs/regles/{04-stack-imposee, 09-tout-pilotable, 10-tout-reglable}.md`, `docs/architecture/crates.md`.
