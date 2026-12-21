# gpu — 3.20 Surfaces de présentation : la part de la carte graphique (Q-6, CL-5, EX-5, EX-15) (partie 1/4)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

### 3.20 Surfaces de présentation : la part de la carte graphique (Q-6, CL-5, EX-5, EX-15)

`GpuSurface` est l'objet natif d'affichage (couche Metal, chaîne d'images Vulkan, chaîne
d'échange DXGI), créé à partir d'une **fenêtre que la surface garde en vie** (ci-dessous), ou à
partir des images d'un runtime XR ou du compositeur de visionOS (vues au pluriel, T-XR-1,
T-XR-2). La **politique** (mode, rythme, images en vol, limiteur, HDR choisi) est à
`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`.

