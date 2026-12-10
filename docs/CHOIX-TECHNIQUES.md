# Choix techniques d'Aria Portail

Choix validés le 10 décembre 2026. Ils engagent cette appli seule.
Un premier essai est fait, avec un prototype jetable resté hors du dépôt.

## En bref

| Sujet | Proposition |
| --- | --- |
| Transport entre les PC | iroh, sans aucun service public de son éditeur |
| Appairage | invitation à usage unique, puis accord à l'écran |
| Capture d'écran | DXGI Desktop Duplication |
| Image | H.264 par Media Foundation, décodé par WebCodecs |

## 1. Transport

Question : comment relier deux PC, sur le réseau local puis par Internet, sans écrire de cryptographie ?

[iroh](https://github.com/n0-computer/iroh) est une bibliothèque Rust : chaque appareil a une clé, la liaison est
chiffrée de bout en bout (QUIC), directe quand c'est possible, par un relais sinon.
[quinn](https://crates.io/crates/quinn) est la brique QUIC seule : la traversée des box et le relais seraient à
écrire.

WebRTC est écarté sans notation : il demande des serveurs de signalisation, STUN et TURN, et l'état de ses
bibliothèques Rust n'a pas été vérifié.

| Critère (poids) | iroh | quinn et notre code |
| --- | --- | --- |
| Joindre un PC par Internet (30) | 5 : traversée et relais fournis | 2 : à écrire |
| Peu de code sensible à écrire (30) | 5 : identité et liaison fournies | 2 : identité, rendez-vous, relais |
| Maturité et sécurité (20) | 3 : 1.0 en juin 2026, aucun audit trouvé | 4 : plus ancien, failles de 2026 corrigées |
| Poids des dépendances (10) | 2 : estimation, non mesuré | 4 : estimation, non mesuré |
| Aucun tiers contacté (10) | 3 : à régler, sinon services publics | 5 : rien par défaut |
| **Total sur 5** | **4,1** | **2,9** |

Conditions à respecter avec iroh :

- partir de la configuration minimale (`presets::Minimal`), sans les relais ni le DNS publics de l'éditeur ;
- le prouver par une capture réseau pendant l'essai ;
- en v0.1, relais coupés : l'invitation porte les adresses du réseau local ;
- figer la version : 1.7.0 est sortie le 10 décembre 2026, les versions s'enchaînent vite.

À revoir si : l'exe dépasse le budget de 25 Mo, un tiers est contacté malgré la configuration, ou le délai ne
descend pas sous 150 ms.

### Ce que la v0.2 demandera

Un relais iroh à toi demande une machine avec une adresse IP publique, un nom de domaine, les ports TCP 80 et 443
et le port UDP 7842. Le relais voit qui parle à qui et le volume, pas le contenu. Où l'héberger reste ouvert.

## 2. Appairage

Le cadrage prévoit « un code comparé sur les deux écrans ». Je propose de le changer.

Un code court n'est sûr que s'il s'appuie sur un protocole particulier : l'écrire nous-mêmes est interdit par le
cadrage, et la bibliothèque Rust qui s'en approche ([spake2](https://docs.rs/spake2)) dit n'avoir jamais été
auditée.

À la place :

1. le PC à contrôler affiche une invitation (sa clé et un secret aléatoire, valable une fois, dix minutes) ;
2. tu la colles sur ton PC ;
3. la liaison vérifie la clé, puis présente le secret ;
4. la personne en face voit le nom de ton PC et accepte ou refuse.

Prix à payer : un long texte à copier, par message pour un proche. Il faut qu'il arrive par un canal où le proche te
reconnaît, car une invitation interceptée et utilisée avant toi laisserait un inconnu demander la connexion.
L'accord à l'écran et la durée limitée réduisent ce risque.

## 3. Capture et image

- **Capture** : DXGI Desktop Duplication donne l'écran entier et les zones qui ont changé. Windows Graphics Capture
  vise plutôt une fenêtre ou un écran précis et peut afficher une bordure. L'écran de connexion et l'UAC restent
  hors d'atteinte sans service (v0.5).
- **Encodage** : H.264 par Media Foundation, en mode faible latence. Rien à embarquer.
- **Décodage** : WebCodecs dans WebView2. Rien trouvé sur son délai dans WebView2 : c'est le premier essai à faire.
  Repli : décodage et affichage natifs.
- **Limite attendue** : H.264 en 4:2:0 peut baver sur le texte en couleur (connaissance générale, à vérifier).

## 4. Licences

Le `deny.toml` du modèle n'autorise pas la licence ISC. Or `rustls-webpki` est sous ISC et `ring` sous
« Apache-2.0 AND ISC » : les deux options de transport l'exigent. Il faudra ajouter `ISC` au `deny.toml`
d'Aria Portail, avec sa raison. L'essai a montré qu'il faut aussi `BSD-2-Clause` (`spez`) ; `cargo deny` passe alors.

## Premier essai

Sur un seul PC : 8,2 ms de la prise à l'affichage, 58,6 images par seconde en 3440 × 1440. Les choix 1 et 3
tiennent. Reste à mesurer entre deux PC.

## Sources, lues le 10 décembre 2026

- [iroh : réseau et relais](https://docs.iroh.computer/configuring-networks.md),
  [héberger un relais](https://docs.iroh.computer/add-a-relay.md),
  [sécurité](https://docs.iroh.computer/concepts/security-privacy.md),
  [versions](https://crates.io/api/v1/crates/iroh)
- [Faille quinn CVE-2026-31812](https://rustsec.org/advisories/RUSTSEC-2026-0037)
- [Faible latence Media Foundation](https://learn.microsoft.com/windows/win32/medfound/codecapi-avlowlatencymode)
- [windows-capture](https://docs.rs/crate/windows-capture/2.0.0)
- Licences : champs de [ring](https://crates.io/api/v1/crates/ring/versions) et
  [rustls-webpki](https://crates.io/api/v1/crates/rustls-webpki/versions) sur crates.io
