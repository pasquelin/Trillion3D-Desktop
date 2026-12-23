# Audit : comment AI Desktop Studio (ADS) télécharge et fait tourner des modèles d'IA, et ce qu'on peut en reprendre dans Trillion3D Desktop — partie 2/2
Index : [etude-modeles-ia.md](005-etudes-etude-modeles-ia.md)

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
   Recommandation : **oui**. Algorithme classique en P6 (rapide, rien à télécharger) ; modèle d'IA seulement s'il le bat à la mesure. Make-It-Animatable écarté tant que le litige Mixamo n'est pas levé.
4. **Quel moteur pour faire tourner les modèles ?**
   Recommandation : un **banc de préparation** (comme DEC-134 pour la physique) entre candle, une liaison llama-cpp (ou son serveur en process enfant) et, pour de petits ONNX, une autre voie ; on garde le meilleur au-delà du bruit (DEC-130). En attendant : process enfant sans réseau.
5. **Dans quel chantier ?**
   Recommandation : **un petit chantier à part pour l'infrastructure**, placé après P8 (ou plus tôt si tu préfères), puis les usages rejoignent P6 (squelette, poids de peau, reciblage) et P8 (assistant). Je ne l'insérerais pas dans P4 ni P6 dont le périmètre est déjà fixé.
6. **Premier modèle de test de l'infrastructure ?**
   Recommandation : **Qwen2.5 1,5 B Instruct en GGUF Q4_K_M (1,12 Go, Apache-2.0)**, ou EfficientSAM-Ti (41 Mo, Apache-2.0) si on veut le plus petit. Il prouve téléchargement, empreinte, chargement, déchargement et commande de bout en bout sans litige de licence.
7. **Quel budget disque et quelle politique de téléchargement ?**
   Recommandation : **jamais de téléchargement sans un geste de la personne**, confirmation au-delà d'un seuil réglable, budget disque réglable (défaut `auto`), refus avant de commencer si ça ne tient pas, purge des morceaux abandonnés après un délai réglable.
8. **Un catalogue distant (mis à jour sans nouvelle version de l'éditeur) ou livré avec l'éditeur ?**
   Recommandation : **livré avec l'éditeur** au début, comme ADS. Si un catalogue distant devient utile, il sera signé.
9. **Permettre à la personne d'ajouter son propre modèle (rang 3 d'ADS) ?**
   Recommandation : **oui plus tard**, avec le même contrôle de format, une action explicite (jamais un clic sur « installer »), et une marque « non vérifié ». Pas dans la première version.
10. **Un assistant LLM dans l'éditeur qui pilote les commandes (MCP) ?**
    Recommandation : **oui comme usage de la deuxième étape** : c'est l'usage qui colle le mieux à PIL-4 et DEC-132. Toute action destructrice demandée par lui passe par une confirmation d'une personne (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` Q4).
11. **Mesures acceptables pour dire qu'un modèle « marche » ?**
    Recommandation : un banc par modèle (temps de chargement à froid, jetons/s ou secondes par maillage, pic mémoire, impact sur le temps d'image de la vue 3D), sur la machine de référence, avec la commande et le commit (règle `AGENTS.md`). Tout ce qui est CUDA est écrit « conçu sans être mesuré ».

---

## Références rapides (fichiers lus)

ADS : `AGENTS.md`, `llms.txt`, `src/shared/domain/localModels.json`, `localModel.ts`, `modelFit.ts`, `src/main/ai/{catalogue,modelInstall,modelStore,manager,admission,hardwareProbe,electronHardwarePort,electronLlamaPort,llamaRuntime,localRuntimes,autoRigHost,autoRigHandlers,ownMotionModel,handlers}.ts`, `src/main/serviceLocalAi.ts`, `src/renderer/src/features/assistant/coreHandlers.ts`, `src/shared/domain/coreActions.ts`, `scripts/pin-models.mjs`, `engine/src/aidesktopstudio_engine/{autorig,motion,adapters,tools}`, `engine/embedded-runtime.json`, `docs/ci/adr/ADR-17…23`, `docs/fr/audits/{mia-phase5,mia-user-download-licence,rig-integration-fix}`, `.agents/audits/pytorch-2026-09-08/RAPPORT.md`, `.agents/rules/mcp.md`.

T3DD : `AGENTS.md`, `CLAUDE.md`, `deny.toml`, `docs/specs/000-suivi/{decisions (DEC-060, 061, 083, 086, 101, 105, 113, 130, 131, 132, 133, 134), P4-assets, P6-animation-audio-interface, P8-editeur, ETAT}.md`, `docs/regles/{04-stack-imposee, 09-tout-pilotable, 10-tout-reglable}.md`, `docs/regles/16-decoupage-en-crates.md`.
