//! La liaison chiffrée entre deux PC (iroh, QUIC et TLS 1.3) et l'échange d'appairage. Aucun service extérieur : ni
//! relais, ni annuaire, ni redirection de port. Ce module ne décide pas qui entre : il le demande à [`Hote`].

use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use iroh::endpoint::{Connection, IncomingAddr, RelayMode, SendStream, presets};
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey};
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

use crate::appairage::origine_admise;

/// Le protocole annoncé à la connexion ; sa version est dans le nom.
pub const ALPN: &[u8] = b"aria-portail/appairage/1";
/// Un message d'appairage est court : au-delà, la connexion est coupée sans lire.
const MESSAGE_MAX: usize = 1024;
/// Connexions traitées en même temps ; les suivantes sont refusées d'emblée.
const SIMULTANEES: usize = 4;
/// Le temps laissé à l'autre pour établir la liaison et envoyer sa demande.
const DELAI_LIAISON: Duration = Duration::from_secs(10);
/// Le temps laissé à la personne pour accepter.
pub const DELAI_ACCORD: Duration = Duration::from_secs(60);

#[derive(Debug, thiserror::Error)]
pub enum Erreur {
    #[error("le port réseau n'a pas pu être ouvert : {0}")]
    Port(String),
    #[error("l'autre PC ne répond pas : vérifie qu'Aria Portail y est en réception et sur le même réseau")]
    Injoignable,
    #[error("l'autre PC a coupé sans répondre : invitation périmée, déjà utilisée ou inconnue")]
    SansReponse,
}

#[derive(Serialize, Deserialize)]
struct Demande {
    /// Absent pour un PC déjà appairé.
    secret: Option<[u8; 32]>,
    nom: String,
    /// Vrai pour ouvrir une session : réservé aux PC appairés, avec un accord à chaque fois.
    #[serde(default)]
    session: bool,
}

/// La réponse de l'autre PC à un appareil qu'il a bien voulu écouter.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Reponse {
    Accepte {
        nom: String,
        /// Vrai si la session donne la souris et le clavier. C'est le PC contrôlé qui le fait respecter.
        #[serde(default)]
        controle: bool,
    },
    Refuse,
}

/// Ce que le PC qui reçoit sait et décide.
pub trait Hote: Send + Sync + 'static {
    /// Cet appareil est-il déjà appairé ?
    fn connu(&self, cle: &EndpointId) -> bool;
    /// Ce secret honore-t-il l'invitation en cours ? Elle est alors consommée.
    fn presenter(&self, secret: &[u8; 32]) -> bool;
    /// Demande à la personne devant le PC ; faux si elle refuse, ne répond pas ou répond déjà à une autre demande.
    fn demander(&self, cle: EndpointId, nom: &str) -> impl Future<Output = bool> + Send;
    /// Retient un appareil accepté ; faux si la liste ne s'enregistre pas.
    fn adopter(&self, cle: EndpointId, nom: &str) -> bool;
    /// Le nom de ce PC.
    fn nom(&self) -> String;
    /// Demande l'accord pour une session avec un PC appairé et montre qu'elle est en cours ; faux si la personne
    /// refuse, ne répond pas, ou si rien ne peut le lui montrer.
    /// Rend rien pour un refus, ou le droit accordé : vrai pour contrôler, faux pour voir seulement.
    fn demander_session(&self, cle: EndpointId) -> impl Future<Output = Option<bool>> + Send;
    /// Tient la session acceptée jusqu'à la coupure, d'un côté ou de l'autre.
    fn tenir(
        &self,
        cle: EndpointId,
        connexion: Connection,
        controle: bool,
    ) -> impl Future<Output = ()> + Send;
    /// Un PC inconnu a été renvoyé sans réponse.
    fn inconnu(&self);
}

/// Ouvre un point d'accès sur cette adresse, avec la clé de ce PC et sans aucun service extérieur.
///
/// # Errors
/// Le port est pris ou refusé par Windows.
pub async fn point_d_acces(cle: SecretKey, adresse: SocketAddr) -> Result<Endpoint, Erreur> {
    Endpoint::builder(presets::Minimal)
        .secret_key(cle)
        .relay_mode(RelayMode::Disabled)
        .alpns(vec![ALPN.to_vec()])
        .clear_ip_transports()
        .bind_addr(adresse)
        .map_err(|e| Erreur::Port(e.to_string()))?
        .bind()
        .await
        .map_err(|e| Erreur::Port(e.to_string()))
}

/// Reçoit les demandes jusqu'à la fermeture du point d'accès.
pub async fn servir<H: Hote>(point: Endpoint, hote: Arc<H>) {
    let places = Arc::new(Semaphore::new(SIMULTANEES));
    while let Some(entrante) = point.accept().await {
        if !matches!(entrante.remote_addr(), IncomingAddr::Ip(a) if origine_admise(a.ip())) {
            entrante.refuse();
            continue;
        }
        let Ok(place) = places.clone().try_acquire_owned() else {
            entrante.refuse();
            continue;
        };
        let hote = hote.clone();
        tokio::spawn(async move {
            let _place = place;
            if let Ok(Ok(connexion)) = tokio::time::timeout(DELAI_LIAISON, entrante).await {
                traiter(connexion, hote.as_ref()).await;
            }
        });
    }
}

/// Une demande. Un inconnu sans secret valable n'obtient rien : la connexion se ferme sans message.
async fn traiter<H: Hote>(connexion: Connection, hote: &H) {
    let cle = connexion.remote_id();
    let lecture = async {
        let (envoi, mut reception) = connexion.accept_bi().await.ok()?;
        let octets = reception.read_to_end(MESSAGE_MAX).await.ok()?;
        let demande: Demande = serde_json::from_slice(&octets).ok()?;
        Some((envoi, demande))
    };
    let Ok(Some((mut envoi, demande))) = tokio::time::timeout(DELAI_LIAISON, lecture).await else {
        connexion.close(0u32.into(), b"");
        return;
    };

    if demande.session {
        traiter_session(connexion, envoi, cle, hote).await;
        return;
    }

    let reponse = if hote.connu(&cle) {
        Reponse::Accepte {
            nom: hote.nom(),
            controle: false,
        }
    } else if demande.secret.is_some_and(|s| hote.presenter(&s)) {
        let accord = tokio::time::timeout(DELAI_ACCORD, hote.demander(cle, &demande.nom)).await;
        if accord == Ok(true) && hote.adopter(cle, &demande.nom) {
            Reponse::Accepte {
                nom: hote.nom(),
                controle: false,
            }
        } else {
            Reponse::Refuse
        }
    } else {
        if demande.secret.is_none() {
            hote.inconnu();
        }
        connexion.close(0u32.into(), b"");
        return;
    };

    if repondre(&mut envoi, &reponse).await {
        // L'autre ferme quand il a lu : fermer ici pourrait perdre la réponse.
        let _ = tokio::time::timeout(DELAI_LIAISON, connexion.closed()).await;
    }
}
/// Envoie la réponse et ferme ce sens de la liaison ; faux si elle ne part pas.
async fn repondre(envoi: &mut SendStream, reponse: &Reponse) -> bool {
    let Ok(octets) = serde_json::to_vec(reponse) else {
        return false;
    };
    envoi.write_all(&octets).await.is_ok() && envoi.finish().is_ok()
}

/// Une demande de session. Un PC qui n'est pas appairé n'obtient rien.
async fn traiter_session<H: Hote>(connexion: Connection, mut envoi: SendStream, cle: EndpointId, hote: &H) {
    if !hote.connu(&cle) {
        hote.inconnu();
        connexion.close(0u32.into(), b"");
        return;
    }
    // Si l'autre abandonne pendant que la question est à l'écran, elle est retirée.
    let accord = tokio::select! {
        accord = tokio::time::timeout(DELAI_ACCORD, hote.demander_session(cle)) => accord.ok().flatten(),
        _ = connexion.closed() => None,
    };
    let reponse = match accord {
        Some(controle) => Reponse::Accepte {
            nom: hote.nom(),
            controle,
        },
        None => Reponse::Refuse,
    };
    let partie = repondre(&mut envoi, &reponse).await;
    if let Some(controle) = accord {
        // Même si la réponse n'est pas partie : `tenir` retire alors ce qui annonçait la session.
        if !partie {
            connexion.close(0u32.into(), b"");
        }
        hote.tenir(cle, connexion, controle).await;
    } else if partie {
        let _ = tokio::time::timeout(DELAI_LIAISON, connexion.closed()).await;
    }
}

/// Se présente à un autre PC : avec le secret d'une invitation, ou sans pour un PC déjà appairé.
///
/// # Errors
/// L'autre PC ne répond pas, ou coupe sans répondre.
pub async fn se_presenter(
    point: &Endpoint,
    cible: EndpointAddr,
    secret: Option<[u8; 32]>,
    nom: &str,
) -> Result<Reponse, Erreur> {
    let connexion = tokio::time::timeout(DELAI_LIAISON, point.connect(cible, ALPN))
        .await
        .map_err(|_| Erreur::Injoignable)?
        .map_err(|_| Erreur::Injoignable)?;
    let echange = async {
        let (mut envoi, mut reception) = connexion.open_bi().await.ok()?;
        let demande = Demande {
            secret,
            nom: nom.to_owned(),
            session: false,
        };
        envoi.write_all(&serde_json::to_vec(&demande).ok()?).await.ok()?;
        envoi.finish().ok()?;
        let octets = reception.read_to_end(MESSAGE_MAX).await.ok()?;
        serde_json::from_slice::<Reponse>(&octets).ok()
    };
    // La personne en face a une minute pour répondre, plus le temps du trajet.
    let reponse = tokio::time::timeout(DELAI_ACCORD + DELAI_LIAISON, echange).await;
    connexion.close(0u32.into(), b"");
    reponse.ok().flatten().ok_or(Erreur::SansReponse)
}

/// Demande une session à un PC appairé. Rend la liaison, à garder ouverte tant que dure la session, et vrai si le
/// contrôle est accordé ; rien s'il refuse.
///
/// # Errors
/// L'autre PC ne répond pas, ou coupe sans répondre.
pub async fn ouvrir_session(
    point: &Endpoint,
    cible: EndpointAddr,
    nom: &str,
) -> Result<Option<(Connection, bool)>, Erreur> {
    let connexion = tokio::time::timeout(DELAI_LIAISON, point.connect(cible, ALPN))
        .await
        .map_err(|_| Erreur::Injoignable)?
        .map_err(|_| Erreur::Injoignable)?;
    let echange = async {
        let (mut envoi, mut reception) = connexion.open_bi().await.ok()?;
        let demande = Demande {
            secret: None,
            nom: nom.to_owned(),
            session: true,
        };
        envoi.write_all(&serde_json::to_vec(&demande).ok()?).await.ok()?;
        envoi.finish().ok()?;
        let octets = reception.read_to_end(MESSAGE_MAX).await.ok()?;
        serde_json::from_slice::<Reponse>(&octets).ok()
    };
    match tokio::time::timeout(DELAI_ACCORD + DELAI_LIAISON, echange)
        .await
        .ok()
        .flatten()
    {
        Some(Reponse::Accepte { controle, .. }) => Ok(Some((connexion, controle))),
        Some(Reponse::Refuse) => {
            connexion.close(0u32.into(), b"");
            Ok(None)
        }
        None => {
            connexion.close(0u32.into(), b"");
            Err(Erreur::SansReponse)
        }
    }
}

#[cfg(test)]
mod tests {
    //! Les essais de bout en bout, entre deux points d'accès de ce PC sur 127.0.0.1.

    use std::sync::Mutex;
    use std::time::Instant;

    use super::*;
    use crate::appairage::Guichet;

    struct Faux {
        guichet: Mutex<Guichet>,
        connus: Mutex<Vec<EndpointId>>,
        accorde: bool,
        demandes: Mutex<Vec<String>>,
        inconnus: Mutex<u32>,
        /// La session tenue côté hôte, et le nombre de sessions terminées.
        tenue: Mutex<Option<Connection>>,
        finies: Mutex<u32>,
    }

    impl Faux {
        fn nouveau(accorde: bool) -> Arc<Self> {
            let mut guichet = Guichet::default();
            guichet.ouvrir([1; 32], Instant::now());
            Arc::new(Self {
                guichet: Mutex::new(guichet),
                connus: Mutex::new(Vec::new()),
                accorde,
                demandes: Mutex::new(Vec::new()),
                inconnus: Mutex::new(0),
                tenue: Mutex::new(None),
                finies: Mutex::new(0),
            })
        }
    }

    impl Hote for Faux {
        fn connu(&self, cle: &EndpointId) -> bool {
            self.connus.lock().unwrap().contains(cle)
        }
        fn presenter(&self, secret: &[u8; 32]) -> bool {
            self.guichet.lock().unwrap().presenter(secret, Instant::now())
        }
        async fn demander(&self, _cle: EndpointId, nom: &str) -> bool {
            self.demandes.lock().unwrap().push(nom.to_owned());
            self.accorde
        }
        fn adopter(&self, cle: EndpointId, _nom: &str) -> bool {
            self.connus.lock().unwrap().push(cle);
            true
        }
        fn nom(&self) -> String {
            "Salon".to_owned()
        }
        async fn demander_session(&self, _cle: EndpointId) -> Option<bool> {
            self.demandes.lock().unwrap().push("session".to_owned());
            self.accorde.then_some(true)
        }
        async fn tenir(&self, _cle: EndpointId, connexion: Connection, _controle: bool) {
            *self.tenue.lock().unwrap() = Some(connexion.clone());
            connexion.closed().await;
            *self.finies.lock().unwrap() += 1;
        }
        fn inconnu(&self) {
            *self.inconnus.lock().unwrap() += 1;
        }
    }

    /// Attend au plus une seconde qu'une condition devienne vraie.
    async fn en_moins_d_une_seconde(condition: impl Fn() -> bool) -> bool {
        let debut = Instant::now();
        while !condition() {
            if debut.elapsed() > Duration::from_secs(1) {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        true
    }

    /// Un hôte qui connaît déjà le visiteur.
    async fn avec_visiteur_connu(accorde: bool) -> (Arc<Faux>, EndpointAddr, Endpoint) {
        let hote = Faux::nouveau(accorde);
        let adresse = recevoir(hote.clone()).await;
        let visiteur = local().await;
        hote.connus.lock().unwrap().push(visiteur.id());
        (hote, adresse, visiteur)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn le_visiteur_coupe_et_l_hote_le_voit_aussitot() {
        let (hote, adresse, visiteur) = avec_visiteur_connu(true).await;
        let (session, controle) = ouvrir_session(&visiteur, adresse, "Bureau")
            .await
            .unwrap()
            .unwrap();
        assert!(controle);
        assert!(en_moins_d_une_seconde(|| hote.tenue.lock().unwrap().is_some()).await);
        assert_eq!(*hote.finies.lock().unwrap(), 0);

        session.close(0u32.into(), b"");
        assert!(en_moins_d_une_seconde(|| *hote.finies.lock().unwrap() == 1).await);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn l_hote_coupe_et_le_visiteur_le_voit_aussitot() {
        let (hote, adresse, visiteur) = avec_visiteur_connu(true).await;
        let (session, controle) = ouvrir_session(&visiteur, adresse, "Bureau")
            .await
            .unwrap()
            .unwrap();
        assert!(controle);
        assert!(en_moins_d_une_seconde(|| hote.tenue.lock().unwrap().is_some()).await);

        hote.tenue
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .close(0u32.into(), b"");
        assert!(
            tokio::time::timeout(Duration::from_secs(1), session.closed())
                .await
                .is_ok()
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn une_session_refusee_ne_s_ouvre_pas() {
        let (hote, adresse, visiteur) = avec_visiteur_connu(false).await;
        assert!(
            ouvrir_session(&visiteur, adresse, "Bureau")
                .await
                .unwrap()
                .is_none()
        );
        assert!(hote.tenue.lock().unwrap().is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn un_inconnu_n_obtient_ni_session_ni_question() {
        let hote = Faux::nouveau(true);
        let adresse = recevoir(hote.clone()).await;
        let intrus = local().await;

        let refus = ouvrir_session(&intrus, adresse, "Intrus").await;
        assert!(matches!(refus, Err(Erreur::SansReponse)), "{refus:?}");
        assert!(hote.demandes.lock().unwrap().is_empty());
        assert!(en_moins_d_une_seconde(|| *hote.inconnus.lock().unwrap() == 1).await);
    }

    async fn local() -> Endpoint {
        point_d_acces(SecretKey::generate(), "127.0.0.1:0".parse().unwrap())
            .await
            .unwrap()
    }

    async fn recevoir(hote: Arc<Faux>) -> EndpointAddr {
        let point = local().await;
        let port = point.bound_sockets().first().unwrap().port();
        let adresse = EndpointAddr::new(point.id()).with_ip_addr(SocketAddr::from(([127, 0, 0, 1], port)));
        tokio::spawn(servir(point, hote));
        adresse
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn une_invitation_acceptee_appaire_puis_le_pc_est_reconnu_sans_secret() {
        let hote = Faux::nouveau(true);
        let adresse = recevoir(hote.clone()).await;
        let visiteur = local().await;

        let reponse = se_presenter(&visiteur, adresse.clone(), Some([1; 32]), "Bureau")
            .await
            .unwrap();
        assert_eq!(
            reponse,
            Reponse::Accepte {
                nom: "Salon".to_owned(),
                controle: false
            }
        );
        let reponse = se_presenter(&visiteur, adresse, None, "Bureau").await.unwrap();
        assert_eq!(
            reponse,
            Reponse::Accepte {
                nom: "Salon".to_owned(),
                controle: false
            }
        );
        // La personne n'a été dérangée qu'une fois.
        assert_eq!(*hote.demandes.lock().unwrap(), ["Bureau"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn une_invitation_rejouee_ou_un_secret_faux_n_obtiennent_rien() {
        let hote = Faux::nouveau(true);
        let adresse = recevoir(hote.clone()).await;
        let premier = local().await;
        se_presenter(&premier, adresse.clone(), Some([1; 32]), "Bureau")
            .await
            .unwrap();

        for secret in [Some([1; 32]), Some([2; 32]), None] {
            let intrus = local().await;
            let refus = se_presenter(&intrus, adresse.clone(), secret, "Intrus").await;
            assert!(matches!(refus, Err(Erreur::SansReponse)), "{refus:?}");
        }
        assert_eq!(hote.demandes.lock().unwrap().len(), 1);
        assert_eq!(hote.connus.lock().unwrap().len(), 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn un_refus_n_appaire_pas_et_consomme_l_invitation() {
        let hote = Faux::nouveau(false);
        let adresse = recevoir(hote.clone()).await;
        let visiteur = local().await;

        let reponse = se_presenter(&visiteur, adresse.clone(), Some([1; 32]), "Bureau")
            .await
            .unwrap();
        assert_eq!(reponse, Reponse::Refuse);
        assert!(hote.connus.lock().unwrap().is_empty());
        let encore = se_presenter(&visiteur, adresse, Some([1; 32]), "Bureau").await;
        assert!(matches!(encore, Err(Erreur::SansReponse)), "{encore:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn un_message_trop_long_est_ignore() {
        let hote = Faux::nouveau(true);
        let adresse = recevoir(hote.clone()).await;
        let visiteur = local().await;

        let refus = se_presenter(&visiteur, adresse, Some([1; 32]), &"x".repeat(MESSAGE_MAX)).await;
        assert!(matches!(refus, Err(Erreur::SansReponse)), "{refus:?}");
        assert!(hote.demandes.lock().unwrap().is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn une_adresse_avec_une_autre_cle_est_injoignable() {
        let hote = Faux::nouveau(true);
        let adresse = recevoir(hote).await;
        let visiteur = local().await;
        let usurpee = EndpointAddr::from_parts(SecretKey::generate().public(), adresse.addrs);

        let refus = se_presenter(&visiteur, usurpee, Some([1; 32]), "Bureau").await;
        assert!(matches!(refus, Err(Erreur::Injoignable)), "{refus:?}");
    }
}
