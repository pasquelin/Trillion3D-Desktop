# gpu — Annexe du §10 : la surface des crates-frontière, et l'audit de chaque appel natif et de chaque `unsafe` de structure (dossier DEC-086) (partie 2/7)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

**L'audit.** Une ligne par **précondition de l'appel natif** que fait la fonction et, depuis
le amendement [`001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4`](amendements/001-les-neuf-reponses-du-mainteneur-aux-questions-du-13-4.md), une ligne par **`unsafe` de structure** (une marque `Send` ou `Sync` posée à la
main : P171 à P179 ; depuis le amendement [`003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1`](amendements/003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1.md), les marqueurs de la déclaration du délégué du lien
d'affichage : P186 à P189 ; la fonction y est « structure »), sur les trois
API (« D », « V », « M » : Direct3D 12, Vulkan, Metal), avec sa source ou « non vérifiée » et le
lot qui la lira. **Statut** dit ce qui la tient, d'un seul mot : `type` (le compilateur),
`possession` (une valeur déplacée ou possédée), `frontière` (la valeur n'est pas fournie par
l'appelant : la frontière la calcule), `contrôle` (vérifiée par la frontière, toujours active),
`développement` (vérifiée seulement en développement), `non tenue` (rien ne la tient en
production : limite connue du mainteneur, DEC-241), `retirée` (une ligne qui ne vaut plus, gardée pour sa numérotation). « Valeur de » dit d'où vient ce que l'API contraint.

