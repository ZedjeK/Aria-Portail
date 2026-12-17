# Fiche projet : Aria Portail

Ce que cette appli a de propre. À relire avant toute modification, et à tenir à
jour quand l'appli change.

| | |
| --- | --- |
| Nom | Aria Portail (dépôt et exe : `Aria-Portail`) |
| Promesse | Prends la main sur tes PC et ceux de tes proches, sans compte ni abonnement. |
| Topics GitHub | `remote-desktop` `remote-support` |
| Capture du README | la fenêtre de session sur un Bureau de démonstration, noms de PC et adresses floutés |
| Symbole de la cartouche | un anneau, le portail (`docs/symbole.svg`) |
| Fond animé | des paquets lumineux qui vont d'un écran à l'autre ; départ et trajet aléatoires ; de 2 à 5 |
| Stack | Rust, Tauri 2, Svelte 5 (TypeScript) |
| Socle | la version épinglée dans `appli/Cargo.toml` et `interface/package.json` |
| Modules en option | `droits` (activé) ; `notifications` en v0.1, `fichiers` à partir de la v0.3 |
| Moteurs et modèles | aucun |
| Droits administrateur | par opération : `regler-pare-feu`, qui ouvre ou retire la règle autorisant le port d'écoute (UDP 47900, ce programme, réseaux privés seulement). Service Windows en v0.5 : demande une décision dans le modèle |
| Démarrage automatique | non |
| Installation | dans `%USERPROFILE%\.Aria-Portail\programme`, comme toute appli Aria (décision 0008) ; dans `%ProgramFiles%\Aria-Portail` si les droits administrateur sont « en permanence » (décision 0017) |
| Port local (interface web) | aucune interface web. Appli serveur du réseau local : UDP 47900 (QUIC, TLS 1.3), seulement pendant la réception, adresses publiques refusées ; à inscrire dans `docs/PORTS.md` du modèle |
| Données de l'utilisateur | `%USERPROFILE%\.Aria-Portail` ; secrètes : clé privée de l'appareil, puis mot de passe d'accès sans surveillance (v0.5), chiffrés par DPAPI |
| Écritures hors du dossier de données | raccourci du Bureau (case décochée d'office) ; à partir de la v0.1, règle de pare-feu (UDP 47900, ce programme, réseaux privés), posée et retirée à ton clic (« Désinstaller » ne la retire pas encore : demande Aria-Modele#224), et inscription aux notifications ; en v0.3, les fichiers reçus, dans le dossier que tu désignes |
| Données reprises d'une ancienne version | aucune |
| Connexions sortantes | `api.github.com` et `github.com` (avec son hôte de téléchargement) pour les mises à jour ; l'autre PC appairé, sur le réseau local (port 47900), à ta demande ; serveur de mise en relation à décider avant la v0.2. Le moteur WebView2, de lui-même : `edge.microsoft.com` (mise à jour de ses composants), puis `msedge.b.tlu.dl.delivery.mp.microsoft.com` en HTTP pour les télécharger, et la recherche d'un proxy (`wpad`) sur le réseau ; à couper par le socle (Aria-Modele#225) |
| Composants tiers embarqués | iroh 1.6.0 (liaison chiffrée) et ses dépendances, en plus de ceux du socle ; la capture, l'encodage et le décodage viennent de Windows et de WebView2, rien d'autre n'est embarqué (voir [CHOIX-TECHNIQUES.md](CHOIX-TECHNIQUES.md)) |
| Réussite de la v0.1 | entre deux PC du réseau local : connexion en moins de 10 s, délai d'affichage sous 150 ms, 15 min sans coupure |
| Prochaine version : objectif | voir l'écran d'un autre PC du réseau local et le contrôler, avec accord en face (v0.1) |
| Non-objectifs | mobile ; macOS et Linux ; compte ou nuage d'un tiers ; connexion invisible pour la personne devant le PC ; fonctions d'entreprise (tickets, intégrations, parc) |
| Plateformes | Windows 11 et Windows 10 22H2 (contrat), x64 |
| Budget | exe sous 25 Mo, mémoire au repos sous 100 Mo, ouverture en moins de 2 s (cibles à mesurer) |

Les fonctions par version, les menaces et les risques sont dans [CADRAGE.md](CADRAGE.md), validé le
10 décembre 2026.
