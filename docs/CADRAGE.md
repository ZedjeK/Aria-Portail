# Cadrage d'Aria Portail

Validé le 10 décembre 2026. La [fiche projet](FICHE.md) dit ce que l'appli est ; cette page dit
quoi construire, dans quel ordre, et contre quoi se défendre. Rien de ce qui suit n'existe encore.

## Besoin

Un outil de prise en main à distance à toi, pour tes PC et pour dépanner tes proches : sans offre payante, sans
compte, sans dépendre du service d'un éditeur.

## Fonctions par jalon

Un jalon est une version utilisable. On le finit avant d'ouvrir le suivant.

### v0.1 : voir et prendre la main (réseau local)

- Appairage de deux PC par une invitation à usage unique, puis un accord à l'écran
- Demande de connexion, acceptée ou refusée par la personne devant le PC
- Écran distant, clavier et souris
- Bandeau visible pendant toute la session, avec un bouton pour couper
- Journal des connexions
- Mesure à l'écran du délai et du débit

### v0.2 : dépanner un proche (Internet)

- Connexion par Internet, sans port à ouvrir chez le proche
- Serveur de mise en relation et relais, incapable de lire les sessions
- Reconnexion après une coupure
- Liste de tes appareils, avec leur état

### v0.3 : fichiers et presse-papiers

- Presse-papiers partagé : texte, images, fichiers
- Glisser-déposer d'un fichier ou d'un dossier dans la session
- Gestionnaire à deux volets (ton PC, le PC distant), façon SFTP
- Reprise d'un transfert coupé, contrôle d'intégrité

### v0.4 : confort de session

- Plusieurs écrans, au choix ou côte à côte
- Qualité réglable (netteté ou fluidité), mise à l'échelle, plein écran
- Son du PC distant ; micro pour se parler
- Messagerie de session
- Annotations à l'écran pour montrer sans toucher
- Montrer seulement ton écran à l'autre
- Raccourcis système transmis à distance
- Écran distant noirci et saisie locale bloquée, avec l'accord donné au début
- Enregistrement de la session, annoncé aux deux côtés

### v0.5 : accès sans personne devant le PC

- Accès à tes machines sans acceptation, par clé d'appareil et mot de passe
- Écran de connexion Windows, fenêtres administrateur (UAC), Ctrl + Alt + Suppr
- Redémarrage à distance et reconnexion
- Réveil par le réseau (Wake-on-LAN)

### Plus tard, à la demande

Impression à distance, tunnel TCP, terminal distant, informations système, groupes d'appareils, plusieurs sessions
en même temps, déploiement silencieux.

### Écarté

Mobile, macOS, Linux, comptes en ligne, tickets et intégrations d'entreprise, assistant par IA, manettes de jeu.

## Origine de la liste

| Source | Lu le 10 décembre 2026 |
| --- | --- |
| [Fonctions de TeamViewer](https://www.teamviewer.com/en/products/remote/features/) | page officielle |
| [README de RustDesk](https://github.com/rustdesk/rustdesk) et [documentation](https://rustdesk.com/docs/en/client/) | pages officielles |
| [Fonctions de Parsec](https://parsec.app/features) | page officielle |
| AnyDesk | page officielle refusée (403) : résumés de recherche seulement |

Quelques fonctions (annotations, redémarrage et reconnexion, raccourcis système) viennent de mes connaissances, sans
vérification. RustDesk est annoncé sous AGPL-3.0 : aucun code n'en sera repris.

## Ce que le contrat Aria ne permet pas encore

| Besoin | Règle actuelle | Quand le trancher |
| --- | --- | --- |
| Écouter sur le réseau local | permis par l'exception « appli serveur du réseau local » | v0.1, dans la fiche |
| Passer par Internet | connexions sortantes en HTTPS seulement ; serveur jamais exposé | avant la v0.2 |
| Écran de connexion et UAC | aucun service Windows | avant la v0.5 |

Les deux dernières demandent une page dans `docs/decisions/` du dépôt modèle.

## Sécurité

« Inviolable » n'existe pas. La cible est vérifiable : chaque ligne ci-dessous devient un test.

### Règles non négociables

- Chiffrement de bout en bout avec TLS 1.3 ou équivalent éprouvé ; aucune cryptographie écrite par nous.
- Chaque appareil a sa clé ; sans appairage préalable, aucune connexion.
- Un droit par usage : voir, contrôler, fichiers, presse-papiers, son.
- Aucune session invisible pour la personne devant le PC.
- Mises à jour vérifiées par le socle.

### Menaces (première passe, STRIDE)

| Frontière | Menace | Scénario | Défense prévue | Preuve attendue |
| --- | --- | --- | --- | --- |
| Réseau | usurpation | un autre PC se fait passer pour le tien | clés épinglées à l'appairage | clé inconnue refusée |
| Réseau | altération, fuite | écoute ou modification du trafic | chiffrement de bout en bout | capture illisible, paquet modifié rejeté |
| Réseau | déni de service | rafale de connexions | limite d'essais, taille bornée | test de charge, fuzzing |
| Appairage | usurpation | invitation interceptée | usage unique, 10 minutes, accord à l'écran | invitation rejouée refusée |
| Relais (v0.2) | fuite | le relais est compromis | il ne détient aucune clé de session | essai avec un relais hostile |
| Pair appairé | élévation | un fichier reçu s'écrit hors du dossier choisi | chemins validés | traversée de chemin refusée |
| Interface | élévation | une donnée distante injecte du script | CSP stricte, aucun HTML distant | essai de XSS |
| Service (v0.5) | élévation | un programme local détourne le service | surface minimale, dossier protégé | essai en Windows Sandbox |
| Personne | usurpation | faux dépanneur au téléphone | pas d'identifiant à dicter à un inconnu | appairage exigé |
| Journal | répudiation | impossible de savoir qui s'est connecté | journal des sessions | recette |

### Ce que l'appli ne pourra pas empêcher

- Un PC déjà infecté, à un bout ou à l'autre.
- Un programme lancé sous le même compte Windows, qui peut lire ce que DPAPI protège.
- Une personne qui accepte l'appairage d'un escroc.

## Risques du projet

| Risque | Probabilité | Impact | Parade | Signal d'alerte |
| --- | --- | --- | --- | --- |
| Image saccadée ou en retard | moyenne | élevé | essai de performance en première issue | délai au-delà de 150 ms |
| Faille ouvrant un PC à un tiers | moyenne | critique | revue de sécurité à chaque PR, essais offensifs | un test de la table échoue |
| Internet sans serveur joignable | élevée | élevé | choisir où héberger le relais avant la v0.2 | aucune machine disponible |
| Périmètre trop large | élevée | élevé | un jalon à la fois, idées nouvelles en issues | jalon de plus de dix issues |
| Antivirus ou SmartScreen | moyenne | moyen | signature SignPath, avertissement expliqué | exe bloqué chez un proche |

## Suite

1. Cadrage et fiche : validés.
2. Transport chiffré, capture et encodage : tranchés dans [CHOIX-TECHNIQUES.md](CHOIX-TECHNIQUES.md).
3. Réaliser la v0.1, une issue à la fois.
