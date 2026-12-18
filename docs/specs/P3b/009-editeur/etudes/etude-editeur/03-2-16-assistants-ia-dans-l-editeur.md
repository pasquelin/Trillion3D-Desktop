# Étude — L'éditeur d'un moteur de jeu et d'application 3D — partie 3/4
Index : [etude-editeur.md](../etude-editeur.md)

### 2.16 Assistants IA dans l'éditeur

**État des lieux** (2025-2026, sources de presse et de documentation ; plusieurs détails
sont contradictoires entre sources) :

- **Unity AI** : bêta ouverte début mai 2026 d'après la presse ; l'assistant a un mode « Poser »
  en lecture seule et un mode « Agent » qui crée, modifie ou supprime des objets et des assets,
  avec **approbation de l'utilisateur** pour les actions qui modifient ; une passerelle pour
  agents tiers et un **serveur MCP officiel**. **source** : [documentation de l'assistant](https://docs.unity3d.com/Packages/com.unity.ai.assistant@1.5/manual/index.html) ;
  [guide](https://buildfastwithai.com/blogs/unity-ai-open-beta-guide-2026) (presse, **non vérifié**).
- **L'app de référence** : un assistant expérimental en panneau depuis la 5.7 ; l'aperçu 5.9 (2026-11-16)
  décrit un accès gradué aux outils (Poser, Lire, Modifier, Auto, Complet), un serveur MCP **dans
  le processus de l'éditeur** (HTTP local, registre d'ensembles d'outils, ports et origines
  autorisées réglables), des outils pour le séquenceur et le profilage. **source** : [article
  unique](https://digitalproduction.com/2026/11/16/unreal-engine-5-9-preview-agents-canvas-and-a-browser-sized-ambition/)
  (**non vérifié** par une seconde source). Des greffons tiers font la même chose en 5.7/5.8.
- **Godot** : plusieurs serveurs MCP, dont Godot AI, un module MIT qui contrôle l'éditeur vivant
  (scènes, nœuds, scripts, signaux, matières, animation) avec des captures d'écran pour que l'agent
  voie ce qu'il a fait. **source** : [Glama](https://glama.ai/mcp/servers/hi-godot/godot-ai) (annuaire, **non vérifié**).
- **Blender** : modules MCP qui ouvrent un serveur à l'intérieur de Blender ; compte d'outils
  annoncé par des vendeurs, non vérifiable. **source** : [dépôt](https://github.com/emeryporter/blender-mcp).

**Ce qui nous donne l'avantage** (**inférence**) : puisque *toute action* du moteur est une
commande enregistrée avec son schéma, sa classe d'effet et son annulation (règle 3, `commandes.md`
§3.4), l'éditeur n'a pas besoin d'un second jeu d'outils pour l'IA : l'agent utilise les mêmes
commandes que le terminal. Le brief P8 note que les concurrents simulent des clics ; nous n'en
avons pas besoin.

1. **Niveaux d'accès par classe d'effet** : lecture seule ; modification d'état annulable ;
   modification avec confirmation ; destructrice. Le niveau par défaut est lecture seule
   (T-PIL-5, `commandes.md`).
2. **Un appel d'agent = un pas d'annulation** (ou un lot), et la personne voit le journal des appels,
   avec un bouton pour tout défaire.
3. **Texte d'origine non fiable** : les noms d'objets, textes de scène, répliques sont marqués
   `untrusted` (T-PIL-5), jamais dans une description d'outil, contre l'injection d'instructions
   par un contenu de projet.
4. L'agent **voit** par des commandes de capture (vue 3D, interface seule) et par la lecture du
   document, pas par la simulation de clics.
5. Les modèles locaux de P8c tournent dans un processus séparé sans réseau ; un modèle distant
   n'est qu'une option nommée, éteinte par défaut, qui envoie ce que la personne autorise.

---

