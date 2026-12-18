# gpu — amendement 17
Index : [gpu.md](001-gpu-sommaire-et-validation.md) · [amendements](../../P2/010-gpu/README.md)

**Amendement 17, « Le nombre d'images baissé ou remonté par `configure`, sous Metal » (2026-12-03 ; écrit par
l'architecte, validé par DEC-233 le 2026-12-04 après huit lectures de sa conformité (`presentation-amendement-18-surface-conformite-2026-12-03.md`, puis `-2` à `-8-2026-12-03.md`), le seul mineur de la huitième versé (`0b1a1b83b`) ; écrit d'abord en brouillon ; la demande de `presentation.md`
amendement 18 lignes 9 et 13, née du G1 de sa première conformité, `.claude/worktrees/comptes-rendus/conformite/presentation-amendement-18-surface-conformite-2026-12-03.md` ;
repris le même jour après sa première lecture, `presentation-amendement-18-surface-conformite-2-2026-12-03.md` du
même dossier : moyens 2 à 4, mineurs 2, 4, 5, 11, 12 et 14 ; puis après sa troisième,
`presentation-amendement-18-surface-conformite-3-2026-12-03.md` du même dossier : moyen 2, mineurs 1 à 7 ; puis après
sa quatrième, `presentation-amendement-18-surface-conformite-4-2026-12-03.md` du même dossier : moyen 1 (la chaîne
refaite par le `configure` qui change le chemin, lignes 1, 2 et 5), mineurs 5, 7 et 8 ; puis après sa cinquième,
`presentation-amendement-18-surface-conformite-5-2026-12-03.md` du même dossier : moyen 1 (la copie de `present`
rangée avec les écritures de la sortie, ligne 6 neuve), mineurs 1, 2, 3, 8 et 9 (lignes 1, 4 et 5) ; et les points
que le code de `gpu-L4` a dû trancher sans texte, remontés par sa relecture complète
(`.claude/worktrees/comptes-rendus/gpu-L4-surfaces-tour-1-zone-b.md`, « Avis sur les dépassements de l'auteur »,
avis 1, 5, 6 et 7, et ses constats 1, 2 et 17), lignes neuves 7 à 10 ; et, à la demande de l'agent qui conduit, la
lecture neuve de l'amendement 15 ligne 14 (b) après la réponse du mainteneur du 2026-12-03 (`leave_full_screen`
gardée), ligne neuve 11 ; puis après sa sixième,
`presentation-amendement-18-surface-conformite-6-2026-12-03.md` du même dossier : moyen 1 (le retour de la sortie après
la copie enchaîné à sa reprise, ligne 6), moyen 2 (la chaîne gardée par un `configure` qui ne change rien de ce
qu'elle fixe : le contrat et la référence changent, ligne 5), mineurs 1 et 3 à 8 (lignes 1, 3, 4, 6 à 9 et cet
en-tête) ; et, à la demande de l'agent qui conduit, les lignes 1, 8 et 10 relues contre la tête de `lot/P2-gpu-L4`,
`84a18685a` ; puis après sa septième, `presentation-amendement-18-surface-conformite-7-2026-12-03.md` du même dossier :
moyen 1 (ce qu'un `configure` qui refait la chaîne retire vraiment sur la référence, lu à `774d3bb67`, ligne 5), moyen 2
(la phrase de l'amendement 16 ligne 1 sur la génération, son remplacement, ligne 5), mineurs 1 à 4 (lignes 4, 5 et 6) ;
précise l'amendement 16 lignes 1, 2, 5, 10, 12, 13, 14 (f), 15 (d) et 16 (a), et l'amendement 15 ligne 14 (b), sans en
retirer de promesse, DEC-264 ;
aucun `unsafe`, aucune crate, aucun paquet neuf)** : `presentation.md` garde sa règle validée, « k + 1 images, posées par `configure` sur la
couche » : sous Metal et sur la référence, il crée la surface au plus grand nombre que k peut demander, puis pose
k + 1 avant la première image et à chaque changement de k, hors de l'image ; sous Vulkan et DXGI, il donne `None`. Sans cette règle, la taille de la réserve de la couche, qui borne seule la file de l'écran sur tout
chemin sans lien d'affichage (la première fenêtre comprise), resterait à 3 quand k vaut 1 : jusqu'à une période de
latence de plus. Le statut et le bloc « Validation » ne changent pas.

