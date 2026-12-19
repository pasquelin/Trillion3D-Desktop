# Étude d'Unreal — export web (courte)

> Étude de la spec `export-web` (DEC-360). Date : 2026-12-19. Elle dit ce que fait Unreal pour
> le navigateur, et qui fixe le niveau à battre. Elle ne contient ni code, ni nom de fichier, ni nom
> de symbole d'Unreal. Aucune lecture du source n'a été utile : Unreal n'a plus de cible web. Les
> constats viennent de la documentation publique d'Epic et de ses forums (sources en fin).

## 1. Le résultat

**Unreal n'exporte plus de jeu vers le navigateur.** La cible « HTML5 » est sortie du moteur à la
version 4.24 (fin 2019). Epic l'a confiée à une extension publique, tenue par la communauté. Unreal 5
n'a jamais eu de cible web. Des copies de la communauté visent encore 4.24 (WebGL 1) et 4.27
(WebGL 2) ; aucune ne vise WebGPU ni Unreal 5 [S1, S2, S3].

**Sa seule voie vers le navigateur est la diffusion de l'image (« Pixel Streaming »).** Le jeu tourne
sur un ordinateur ou un serveur avec un GPU. Le navigateur reçoit une vidéo par WebRTC et renvoie les
entrées. La version 2 de ce greffon existe depuis Unreal 5.5 ; Epic la dit « expérimentale » [S4, S5].

Le niveau à battre ne vient donc pas d'Unreal : il vient des meilleurs moteurs qui exportent vers le
web (étude `002-…`, §2). Contre Unreal, le gain est simple à dire : **nous exportons, lui non**.

## 2. Ce que fait la diffusion de l'image

| Point | Constat | Source |
|---|---|---|
| Où tourne le jeu | une instance de l'application par joueur, sur une machine avec GPU | [S4] [S6] |
| Encodage | une session d'encodage matériel par pair (H.264 sur NVIDIA, AMD, Apple ; AV1 sur NVIDIA Ada ou plus récent) ; un plafond de sessions réglable | [S5] |
| Transport | WebRTC ; serveur de signalisation ; serveurs STUN et TURN pour traverser les réseaux | [S5] [S7] |
| Plusieurs joueurs sur une instance | non prévu : un usage « un à un », d'après une réponse du forum | [S6] |
| Maturité | version 2 dite expérimentale ; des rapports d'image qui ne démarre pas après un rechargement | [S4] [S6] |

## 3. Défauts relevés (pour la spec)

| Id | Défaut | Mécanisme et coût | D# |
|---|---|---|---|
| `EW-F1` | Aucune cible web | un projet Unreal 5 ne produit aucun dossier jouable dans un navigateur | hors liste |
| `EW-F2` | Coût par joueur | une instance et une session d'encodage par joueur : le coût du serveur croît avec chaque joueur | hors liste |
| `EW-F3` | Latence du réseau dans chaque geste | entrée vers le serveur, rendu, encodage, réseau, décodage : chaque geste paie un aller-retour | D15 |
| `EW-F4` | Image dégradée par la vidéo | l'image vue est une vidéo compressée à débit borné ; le texte fin et le bruit souffrent | hors liste (C-11) |
| `EW-F5` | Infrastructure obligatoire | signalisation, STUN, TURN, machines à GPU : rien ne s'héberge en fichiers statiques | hors liste |
| `EW-F6` | Hors ligne impossible | la page sans réseau ne joue pas | hors liste |

## 4. Fonctions d'Unreal sur le sujet, et ce que la spec en fait

| Fonction d'Unreal | Ce que la spec fait |
|---|---|
| Préparer le jeu pour une plateforme (cuisson, assemblage) | `project.bundle.run` cible `web` (spec 023), qui appelle `project.web.run` (cette spec) |
| Réglages par plateforme et profils d'appareil | profil `web` de la cuisson (018) ; niveaux de rendu, départ « moyen » au plus (369) |
| Lancer sur l'appareil | `project.web.serve` et `project.web.open` : serveur de développement avec les bons en-têtes |
| Diffuser l'image vers un navigateur | **non repris dans P8** (DEC-214) ; question rouverte avec P9 |
| Ancienne cible HTML5 (WebGL, Emscripten, un seul fil) | dépassée : WebGPU, WebAssembly à fils et SIMD quand la page est isolée, un fil sinon (DEC-211) |

## Sources (lues le 2026-12-19)

- [S1] Forum d'Unreal, « HTML5 support » : https://forums.unrealengine.com/t/html5-support/1362189
- [S2] Forum d'Unreal, « UE5 Export to HTML5 » : https://forums.unrealengine.com/t/ue5-export-to-html5/1625616
- [S3] Résumé d'un tiers, « Unreal Engine HTML5 export, what happened » : https://www.summerengine.com/make-great-games/unreal-engine-html5-export
- [S4] Epic, « Why Pixel Streaming 2? » : https://dev.epicgames.com/documentation/en-us/unreal-engine/pixel-streaming-2-overview-in-unreal-engine
- [S5] Epic, référence de la diffusion de l'image : https://dev.epicgames.com/documentation/en-us/unreal-engine/unreal-engine-pixel-streaming-reference
- [S6] Forum d'Unreal, « Using Pixel Streaming 2 for Web Service » : https://forums.unrealengine.com/t/using-pixel-streaming-2-for-web-service-client-isolation-and-performance-questions/2496269
- [S7] Infrastructure de la diffusion, page STUN et TURN : https://github.com/EpicGames/PixelStreamingInfrastructure/wiki/STUN-TURN-Configuration
