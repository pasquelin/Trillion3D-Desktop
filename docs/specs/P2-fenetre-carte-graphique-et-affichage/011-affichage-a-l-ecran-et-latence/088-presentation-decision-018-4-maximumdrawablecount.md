# presentation — amendement 18, suite 4
Index : [presentation.md](011-presentation-sommaire-et-validation.md) · [amendements](../../P2/011-presentation-et-latence/README.md)

**Sources lues pour cet amendement** (le 2026-12-03) : **AP1**, Apple, « maximumDrawableCount », documentation de
Core Animation (`https://developer.apple.com/documentation/quartzcore/cametallayer/maximumdrawablecount`) : « You
can set this value to `2` or `3` only » ; « The default value is `3` ». **VK1**, Khronos, « VkPresentModeKHR »
(`https://docs.vulkan.org/refpages/latest/refpages/source/VkPresentModeKHR.html`) : FIFO est le seul mode de
présentation que tout pilote doit porter. **MS1**, Microsoft, « Swap chains » (Direct3D 12,
`https://learn.microsoft.com/windows/win32/direct3d12/swap-chains`) : les deux effets à bascule, les seuls admis,
demandent plus d'un tampon ; et « DXGI_SWAP_CHAIN_DESC1 »
(`https://learn.microsoft.com/windows/win32/api/dxgi1_2/ns-dxgi1_2-dxgi_swap_chain_desc1`) : de deux à seize
tampons en modèle à bascule. Lues le 2026-12-03, pour la troisième lecture : **VK2**, Khronos, spécification Vulkan,
chapitre « Window System Integration », la progression de l'acquisition
(`https://docs.vulkan.org/spec/latest/chapters/VK_KHR_surface/wsi.html#swapchain-acquire-forward-progress`) : avec S
images et M le plus grand `minImageCount` des modes de la chaîne (ou `minImageCount` seul), l'acquisition faite avec au
plus S − M images acquises « must return in finite time » ; **VK5**, le même chapitre, `vkQueuePresentKHR`
(`https://docs.vulkan.org/spec/latest/chapters/VK_KHR_surface/wsi.html#vkQueuePresentKHR`) : « Upon reacquiring the
image and transitioning it away from the VK_IMAGE_LAYOUT_PRESENT_SRC_KHR layout, the contents will be the same » ;
**VK6**, le même chapitre, `vkGetSwapchainImagesKHR`
(`https://docs.vulkan.org/spec/latest/chapters/VK_KHR_surface/wsi.html#vkGetSwapchainImagesKHR`) : « All presentable
images are initially in the VK_IMAGE_LAYOUT_UNDEFINED layout ». Lue le 2026-12-03, pour la quatrième lecture (mineur
6) : **MS2**, Microsoft, « D3D12 Enhanced Barriers », la spécification des barrières renforcées que la frontière
Direct3D 12 de `gpu.md` emploie (`https://microsoft.github.io/DirectX-Specs/d3d/D3D12EnhancedBarriers.html`), la
section sur la compatibilité avec les états anciens, « Initial Resource State » : « Swap Chain textures are initially
created in D3D12_BARRIER_LAYOUT_COMMON » ; et l'énumération `D3D12_BARRIER_LAYOUT`, où `D3D12_BARRIER_LAYOUT_COMMON` et
`D3D12_BARRIER_LAYOUT_PRESENT` valent tous deux 0 ; elle remplace la page des états anciens citée jusqu'ici sous ce
sigle. **Les sigles des deux amendements** (mineur 5 de la quatrième lecture) : VK2 et MS1 désignent les mêmes pages
ici et dans `gpu.md` amendement 17 ; VK3 et VK4 n'y sont que de `gpu.md` (`VkSurfaceCapabilitiesKHR`,
`VkSwapchainCreateInfoKHR`) et MS3 aussi (`ResizeBuffers`) ; VK1, VK5, VK6 et AP1 ne sont qu'ici. Lues le 2026-12-03,
pour la sixième lecture (moyen 1), et citées aussi par `gpu.md` amendement 17 ligne 6 sous les mêmes sigles, avec
MS2 : **VK7**, Khronos, spécification Vulkan, chapitre « Synchronization and Cache Control »
(`https://docs.vulkan.org/spec/latest/chapters/synchronization.html`) : « an execution dependency chain exists if the
intersection of ScopedOps2 in ExeDepA and ScopedOps1 in ExeDepB is not an empty set » ; « writes performed by a layout
transition are automatically made available » ; **VK8**, LunarG, « Synchronization Validation »
(`https://vulkan.lunarg.com/doc/view/latest/mac/synchronization_usage.html`) : la validation de synchronisation de la
couche de validation, éteinte par défaut, cherche les conflits entre commandes, soumissions et files, les changements
de disposition compris ; et, dans MS2, le tableau des accès : `D3D12_BARRIER_ACCESS_NO_ACCESS` va avec « any valid sync
bits ».

**Ce qui reste ouvert** : (1) la demande à `gpu.md` de la ligne 13, portée par `gpu.md` amendement 17 en brouillon :
la règle de la ligne 9 en dépend ; (2) l'écart suivi de la ligne 10, à joindre par l'agent qui conduit à celui de
`HISTORY_RATE_UNTIL_CEILING` dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md` ; (3) la demande à `render-graph.md` de la ligne 13 (une sortie par image en vol, la dernière
écriture de `output`, `output_write`, `rendered_for`, la reprise de la même sortie k_max images plus tard, après la
passe finale), que porte sa ligne du §13.6 ;
(4) `[à vérifier]` : l'attente courte de l'acquisition en `direct` sous Vulkan, relevée par `vulkan-L1` à la première
machine Vulkan (`gpu.md` amendement 17 ligne 2) ; (5) `[à vérifier]` : les coupures de tête et de queue d'une bande
de rendu émises hors de sa passe de rendu, sous Vulkan et Direct3D 12 (ligne 14) ; (6) la demande à `gpu.md` du
moyen 1 de la cinquième lecture (la copie de `present` rangée par la réalisation, `FinalStep`, `OutputLastWrite` pris
de `t3dd_gpu`), portée par `gpu.md` amendement 17 ligne 6 en brouillon : les lignes 3, 12, 13 et 14 en dépendent ;
(7) `[à vérifier]` : sous Metal, ce que l'écran montre en `copy` à deux images en vol, la coupure de la copie posée
(`exemple-L2`, `gpu.md` amendement 17 ligne 6) ; sous DXGI, l'attente du passage à `direct` ou de sa sortie (ligne
14, `d3d12-L1`) ; (8) `[à vérifier]` : que la validation de synchronisation dise, sous lavapipe, le retour de la sortie
sans étage « après » d'une soumission à une autre sur la même file (`gpu.md` amendement 17 lignes 4 et 6, `vulkan-L1`
et `vulkan-L2`).

