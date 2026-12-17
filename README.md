<p align="center">
  <img src="docs/logo.png" width="160"
    alt="Logo d'Aria Portail : le A néon de la famille Aria dans sa cartouche, avec un anneau orange">
</p>

<h1 align="center">Aria Portail</h1>

<p align="center">
  <strong>Prends la main sur tes PC et ceux de tes proches, sans compte ni abonnement.</strong>
</p>

<p align="center">
  <a href="https://github.com/ZedjeK/Aria-Portail/releases/latest">
    <img src="https://img.shields.io/github/v/release/ZedjeK/Aria-Portail?label=version&color=f28c28" alt="Dernière version">
  </a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078d4" alt="Windows 10 ou 11, 64 bits">
  <img src="https://img.shields.io/badge/t%C3%A9l%C3%A9m%C3%A9trie-aucune-2ea44f" alt="Aucune télémétrie">
  <a href="LICENSE">
    <img src="https://img.shields.io/github/license/ZedjeK/Aria-Portail?label=licence&color=5b7cfa" alt="Licence MIT">
  </a>
</p>

<p align="center">
  <a href="https://github.com/ZedjeK/Aria-Portail/releases/latest"><strong>Télécharger la dernière version</strong></a>
  · <a href="#installation">Installation</a>
  · <a href="#limites-à-connaître">Limites à connaître</a>
</p>

<!--
  La capture de l'appli : retire ce commentaire quand docs/capture.png existe (fiche, « Capture du README »).
  Le texte alternatif décrit ce que montre l'écran ; les données personnelles sont floutées
  (recette, « Avant le tag »).

<p align="center">
  <img src="docs/capture.png" width="900" alt="Aria Portail : ce que montre la capture, en une ou deux phrases">
</p>
-->

## Ce qu'il fait

**En construction : aucune version n'est publiée.** Le code sait appairer deux PC du même réseau local, par une
invitation à usage unique puis un accord à l'écran, et montrer l'écran de l'un à l'autre pendant une session que tu vois
et que tu coupes, avec la souris et le clavier si tu les accordes.
Le plan est dans [docs/CADRAGE.md](docs/CADRAGE.md).

Ce qu'il ne fera pas, par choix : ni mobile, ni macOS, ni Linux, ni compte en ligne, ni session invisible pour la
personne devant le PC.

## Avant de commencer

Windows 11, ou Windows 10 22H2, en 64 bits. L'appli ne demande rien d'autre à
installer : WebView2, le moteur d'affichage de Windows, y est déjà présent (s'il
manque, voir « Si ça ne marche pas »).

## Installation

1. Télécharge `Aria-Portail-<version>.zip` depuis la page des versions.
2. Décompresse d'abord le zip en entier : clic droit, « Extraire tout ».
   Lancé depuis l'aperçu du zip dans l'Explorateur, l'exe ne s'installe pas : il
   te demande de décompresser d'abord.
3. Lance `Aria-Portail.exe` depuis le dossier obtenu. L'appli s'installe avant
   de s'ouvrir :
   - **Installer** range l'exe et ses fichiers dans
     `%USERPROFILE%\.Aria-Portail\programme`, garde la version précédente, puis
     relance l'appli depuis là. La case « Créer un raccourci sur le Bureau »,
     décochée d'office, ajoute un raccourci sur ton Bureau seulement ; un
     raccourci du même nom qui pointe vers un autre programme reste tel quel.
   - **Annuler** ferme l'appli sans rien installer.

   Le dossier décompressé ne sert plus ensuite : tu peux le supprimer.

Si Windows ou ton antivirus bloque l'exe, voir « Si ça ne marche pas ».

## Si ça ne marche pas

- **« WebView2 n'est pas installé »** : WebView2 est le moteur d'affichage de
  Windows qui dessine la fenêtre de l'appli. Il ne manque que rarement, sur
  certains Windows 10. L'appli propose d'ouvrir la page de Microsoft : installe
  « Microsoft Edge WebView2 Runtime », puis relance l'appli. La page :
  https://developer.microsoft.com/microsoft-edge/webview2/consumer/
- **« Windows a protégé votre ordinateur »** (SmartScreen) : l'exe n'est pas
  signé, et Windows se méfie d'un exe qu'il voit peu. Clique sur « Informations
  complémentaires », puis sur « Exécuter quand même ».
- **L'antivirus met l'exe en quarantaine** : un exe récent et non signé est
  parfois pris pour suspect. Vérifie d'abord qu'il vient de la page des versions
  de ce dépôt : l'empreinte du zip (`Get-FileHash`) doit être celle du fichier
  `.sha256` publié avec la version, et `gh attestation verify` confirme sa
  provenance (voir les notes de version). Restaure-le ensuite depuis la
  quarantaine, et signale le faux positif à l'éditeur de ton antivirus.
- **« Aria Portail doit d'abord être décompressé »** : l'exe a été lancé depuis
  l'aperçu du zip, et l'Explorateur n'en a extrait que l'exe, sans les fichiers
  livrés à côté de lui. Ferme le message, décompresse le zip en entier (clic
  droit, « Extraire tout »), puis lance l'exe du dossier obtenu.

Pour signaler un problème : dans l'appli, page « Journal », bouton « Exporter le
diagnostic ». Le texte copié (version, Windows, réglages, dernières lignes du
journal) ne contient aucun secret, et le chemin de ton profil Windows y devient
`%USERPROFILE%`. Relis-le avant de le coller dans le formulaire de bug du dépôt :
des noms de fichiers que tu as choisis peuvent y figurer. L'appli n'envoie rien
elle-même.

## Premiers pas

Au premier lancement, un assistant présente l'appli et règle l'essentiel ; il se rouvre depuis les Paramètres.

Pour appairer deux PC du même réseau local :

1. sur le PC à joindre, clique sur « Créer une invitation », puis « Copier » ;
2. sur l'autre PC, colle-la sous « Rejoindre un PC » et clique sur « Appairer » ;
3. sur le PC à joindre, clique sur « Accepter ».

Après un redémarrage, « Recevoir » rend ce PC joignable par les PC déjà appairés, sans nouvelle invitation.

Pour ouvrir une session, clique sur « Se connecter » à côté d'un PC appairé. La personne devant ce PC accepte ou
refuse à chaque fois. Tant que la session dure, un bandeau au premier plan nomme le PC connecté ; « Couper » l'arrête
des deux côtés. Fermer l'appli, arrêter de recevoir ou oublier ce PC la coupe aussi.

Celui qui se connecte voit l'écran principal de l'autre, ajusté à sa fenêtre ou en « Taille réelle ». Le PC regardé
doit avoir une carte graphique capable d'encoder en H.264 ; sinon la page le dit.

Pendant la session, une ligne donne le délai et le débit, rafraîchis chaque seconde ; « Masquer la mesure » la retire
et arrête de mesurer. Le délai va d'une question posée à l'autre PC jusqu'à l'image qui y répond, dessinée chez toi :
capture, encodage, trajet et décodage, chronométrés avec l'horloge de ton PC seulement. Le débit est celui des images
reçues.

La personne devant le PC choisit à chaque session : « Voir seulement », ou « Accepter le contrôle » pour donner aussi sa
souris et son clavier. Celui qui contrôle clique sur l'image pour taper ; les accents passent, que les claviers soient
AZERTY ou QWERTY.

Windows peut demander d'autoriser Aria Portail sur le réseau : réponds « réseau privé » seulement.

## Où sont tes données

Tout est dans `%USERPROFILE%\.Aria-Portail` :

- `reglages.json` : tes réglages ;
- `journal.json` : les 500 dernières opérations ;
- `sauvegardes\` : une copie datée avant chaque modification, et la version précédente de l'appli ; une copie
  se restaure depuis la page « Journal », après une copie de l'état actuel ;
- `appareils.json` : les PC appairés (clé publique, nom, date, adresses sur ton réseau) ;
- `secrets\` : la clé de ce PC, chiffrée pour ton compte Windows ;
- `cache\` : données de l'interface et fichiers de travail, recréés au besoin ;
- `programme\` : l'appli installée.

Supprimer ce dossier efface tes réglages et tes données : l'appli repart à neuf.
Pour retirer l'appli elle-même, passe d'abord par « Désinstaller » (voir plus bas).

## Désinstaller

Dans les paramètres, le panneau « Installation » a un bouton « Désinstaller ». Il
retire tout ce que l'appli a écrit hors de son dossier de données :

- le démarrage avec Windows, si l'appli en a un (ses entrées dans le registre de
  ton compte) ;
- le raccourci du Bureau, seulement s'il pointe vers l'appli ;
- les fichiers de l'appli dans `programme\`, une fois l'appli fermée ; ce que tu
  y as ajouté toi-même reste. Pour cela, l'appli laisse une copie de son exe
  dans `cache\` : elle part avec le dossier de données.

Tes données restent dans `%USERPROFILE%\.Aria-Portail`, et l'appli te dit où
elles sont : pour tout effacer, supprime ce dossier une fois l'appli fermée.

« Désinstaller » ne retire pas la règle du pare-feu : avant de désinstaller, retire-la avec « Retirer l'autorisation »,
dans « Mes PC ». Sinon, elle reste dans Windows (Pare-feu Windows Defender, règles de trafic entrant,
« Aria-Portail : liaison entre PC ») et ne sert plus à rien.

Avec une version qui n'a pas encore ce bouton : décoche d'abord « Démarrer avec
Windows » dans les paramètres (sinon son entrée reste dans le registre), quitte
l'appli, puis supprime le raccourci du Bureau s'il existe et le dossier
`programme\` du dossier de données.
Tes données restent tant que tu ne supprimes pas tout le dossier de données.

## Mises à jour

Au lancement, l'appli regarde s'il existe une nouvelle version : une seule
requête, vers la page des versions de ce dépôt sur GitHub, sans rien qui
t'identifie. Une case des paramètres coupe cette recherche.

Quand une version plus récente existe, un bandeau « Mise à jour disponible »
s'affiche en haut de la fenêtre ; « Voir » ouvre le détail et les notes de
version. Rien ne se télécharge ni ne s'installe sans ton clic sur « Installer la
mise à jour ». L'appli télécharge alors le zip de la version, vérifie sa taille
et son empreinte, garde ta version actuelle dans `sauvegardes\versions\`, met
la nouvelle à sa place et se relance.

Pour revenir à la version précédente : quitte l'appli, puis copie les fichiers
de `sauvegardes\versions\<version>\` à la place de ceux de l'appli.

## Sécurité

- **Droits** : l'appli se lance sans droits administrateur. Une seule opération les demande, à ton clic : poser ou
  retirer la règle du pare-feu. Windows te demande alors ton accord dans sa propre fenêtre ; refuser ne casse rien.
- **Pare-feu** : pour être joint, ce PC a besoin d'une règle de Windows : UDP, port 47900, ce programme seulement,
  réseaux privés seulement (ni public, ni domaine). L'appli te l'explique avant, puis Windows demande l'accord ;
  « Retirer l'autorisation », dans « Mes PC », la retire. La règle passe par l'interface du pare-feu de Windows, sans
  commande, et rien n'est ouvert sur ta box.
- **Connexions sortantes** : `api.github.com` pour chercher une mise à jour (si
  la case est cochée), puis `github.com` et son serveur de fichiers pour la
  télécharger, sur ton clic ; l'autre PC, sur ton réseau local (port UDP 47900), à ta demande.
- **Connexions du moteur d'affichage** : WebView2, le moteur de Windows, joint Microsoft de lui-même, sans que l'appli
  le demande. Vers une minute après le lancement, il interroge `edge.microsoft.com` pour mettre à jour ses composants,
  puis les télécharge depuis `msedge.b.tlu.dl.delivery.mp.microsoft.com` (en HTTP, par le service de transfert de
  Windows, BITS). Il cherche aussi un proxy sur ton réseau (nom `wpad`), comme un navigateur.
- **Écoute** : le port UDP 47900, seulement de « Créer une invitation » ou « Recevoir » à « Arrêter de recevoir » ou à la fermeture.
  Une connexion venant d'une adresse publique est refusée. La liaison est chiffrée de bout en bout (QUIC, TLS 1.3),
  sans relais ni annuaire extérieur.
- **Secrets** : chiffrés avec la protection des données de Windows (DPAPI) pour
  ton compte, un fichier par secret dans `secrets\`. Une autre appli lancée sous
  ton compte Windows peut les déchiffrer : cette protection vise la copie du
  dossier sur un autre compte ou un autre PC. L'appli y garde la clé qui identifie ce PC.

Signature du code (code signing policy) : voir
[docs/POLITIQUE-SIGNATURE.md](docs/POLITIQUE-SIGNATURE.md).

Pour signaler une faille : voir [SECURITY.md](SECURITY.md).

## Limites à connaître

Contrôle : accorder le contrôle, c'est laisser faire tout ce que tu peux faire. Ctrl + Alt + Suppr, la touche Windows,
les demandes d'administrateur et les fenêtres lancées en administrateur restent hors d'atteinte. Pendant un contrôle,
aucun autre PC ne peut s'appairer. Si Aria Portail est tué brutalement, une touche tenue peut rester enfoncée : appuie
dessus une fois.

Image : l'écran principal seulement, sans curseur ni son. L'écran de connexion et les demandes d'administrateur ne se
voient pas : l'image s'y fige, puis reprend. Un écran tourné n'est pas redressé. Un texte très fin ou coloré peut
baver (H.264). Rien n'a encore été mesuré entre deux PC. Un PC resté dans une version d'avant la mesure ne répond
pas : le délai reste vide.

Bandeau : il reste au-dessus des fenêtres ordinaires, pas d'une application en plein écran exclusif, ni de l'écran de
connexion ou d'une demande d'administrateur. Si le réseau tombe, la session ne se ferme qu'après le délai de la
liaison. Un PC appairé peut redemander une session aussitôt après un refus : oublie-le s'il insiste.

Pare-feu : la règle ne sert que sur un réseau que Windows classe « Privé » ; si le tien est « Public », passe-le en
« Privé » (Paramètres de Windows, Réseau). Pour poser la règle, une copie de l'exe de ton dossier de profil est lancée
avec les droits administrateur. Un programme lancé sous ton compte Windows pourrait remplacer cet exe : l'appli
vérifie son empreinte juste avant, et refuse si un `.dll` est posé à côté, mais l'accord de Windows reste le dernier
garde-fou.

Appairage : une invitation interceptée avant d'avoir servi permet de demander l'appairage, que tu peux encore refuser.
Un programme lancé sous ton compte Windows peut modifier la liste des PC appairés. Un autre PC du réseau qui connaît
la clé publique du tien peut annuler une invitation en cours par des essais faux.

WebView2 : ses connexions vers Microsoft (voir « Sécurité ») ne sont pas encore coupées. La fenêtre de l'appli est
créée par le socle Aria, qui doit s'en charger
([Aria-Modele#225](https://github.com/ZedjeK/Aria-Modele/issues/225)). Elles ont été relevées dans Windows Sandbox, sur
des profils neufs de quelques minutes et sans compte Microsoft : un profil ancien ou un compte connecté peut en montrer
d'autres.

Mises à jour : l'empreinte SHA-256 vérifie que le téléchargement est intact, pas
d'où il vient. La provenance repose sur le compte GitHub de l'auteur, sur les
releases immuables (une version publiée ne change plus) et sur l'attestation de
provenance que GitHub enregistre pour chaque zip (`gh attestation verify`, voir
les notes de version). Si le compte de l'auteur était compromis, une version
piégée pourrait quand même être proposée.

Projet personnel, sans audit de sécurité indépendant.

## Provenance des composants

La liaison chiffrée vient d'[iroh](https://github.com/n0-computer/iroh) (MIT ou Apache-2.0). Le détail est dans
[LICENCES-TIERS.txt](LICENCES-TIERS.txt).

## Compiler soi-même

Il faut Rust, installé par [rustup](https://rustup.rs), et Node.js 24 (la version
exacte, celle de la CI, est dans `.node-version`). Puis, dans
le dossier du dépôt :

```powershell
rustup toolchain install
.\tools\tester.ps1
.\build.ps1
```

`rustup toolchain install` prend la version de Rust écrite dans
`rust-toolchain.toml`.

Pour le contrôle des dépendances Rust que fait aussi la CI (licences, failles
connues), installe cargo-deny : `cargo install cargo-deny --version 0.20.2 --locked`.
Sans lui, `tester.ps1` saute ce contrôle et le dit.

`tester.ps1` lance les contrôles et les tests de l'interface et du Rust ;
`build.ps1` construit l'exe dans `.work\sortie\`.

L'exe que tu compiles n'est pas identique, octet pour octet, à celui de la page
des versions : la compilation n'est pas reproductible. Pour compiler une version
publiée, pars de son tag (`git switch --detach vX.Y.Z`) ; le fichier
`BUILDINFO.txt` de son zip dit de quel commit elle vient. Pour vérifier l'exe
publié lui-même, compare l'empreinte du zip à son fichier `.sha256` et lance
`gh attestation verify` (voir « Si ça ne marche pas »).

Les compilations de Rust prennent vite plusieurs gigaoctets : `.\tools\nettoyer.ps1` libère
cette place (il montre ce qu'il supprimerait et demande ton accord ; la compilation suivante
sera plus longue).

## Structure

```text
appli/        l'exe Tauri : identité de l'appli et ses propres commandes, posées sur le socle partagé
  capabilities/   ce que la fenêtre principale a le droit d'appeler, en plus de ce que le socle autorise
interface/    l'interface en Svelte et TypeScript (pages, dialogues, composants)
tools/        contrôles, version, zip de release
docs/         logo, fiche du projet, contrat, notes de version
build.ps1     construction de l'exe
```

Les règles communes à toutes les applis Aria (données, réseau, installation, mises
à jour, interface) sont dans [docs/CONTRAT.md](docs/CONTRAT.md), et le guide commun
(installer, mettre à jour, revenir en arrière, désinstaller) dans
[docs/GUIDE.md](docs/GUIDE.md). Le socle partagé
qui les tient (crate `aria-coeur` : dossier de données, réglages, journal, secrets,
installation, mises à jour, icône, désinstallation) vient du dépôt modèle, à la
version épinglée dans `appli/Cargo.toml`. Chaque semaine, le workflow « Monter le
socle » ouvre une PR quand une version plus récente est publiée.

## Licence

MIT : voir [LICENSE](LICENSE). Les composants embarqués gardent leur propre
licence : voir [LICENCES-TIERS.txt](LICENCES-TIERS.txt).
