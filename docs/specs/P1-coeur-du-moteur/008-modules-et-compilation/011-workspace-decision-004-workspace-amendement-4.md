# workspace — amendement 4
Index : [workspace.md](001-workspace-sommaire-et-validation.md) · [amendements](../../P1/008-modules-et-build/README.md)

### Amendement 4 (2026-11-20, validé par DEC-231)

Trouvé par les tours 2 et 3 de la relecture complète de `core-LT1` : (1) le contrôle des fuites de features couvre aussi les déclarations de dépendances des membres, sous un identifiant à part, `platform-dependency-leaks`, pour que chaque identifiant garde une seule forme de champs ; la condition de cible se lit comme le projet l'écrit (`sysctl` sous les systèmes d'Apple, `objc2` sous `target_vendor = "apple"`) (§15.3) ; (2) la liste de l'analyse web ajoute `ToSocketAddrs::to_socket_addrs` (la résolution d'un nom ; une adresse en chiffres se lit par `SocketAddr`), `std::env::current_exe`, `std::env::set_current_dir`, `std::process::id`, `std::process::exit` et `std::process::abort` (§15.18).

