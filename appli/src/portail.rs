//! L'appairage dans l'appli : la clé de ce PC, la réception (ouverte seulement quand tu la demandes), la demande
//! montrée à l'écran et la liste des appareils. Les règles sont dans [`crate::appairage`], le réseau dans
//! [`crate::liaison`].

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use aria_coeur::Dossier;
use aria_coeur::fenetre;
use aria_coeur::journal;
use aria_coeur::secrets::{Coffre, Dpapi};
use iroh::endpoint::Connection;
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey, TransportAddr, Watcher};
use serde::Serialize;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter};
use tokio::sync::oneshot;

use crate::appairage::{self, Appareil, Appareils, Guichet, Invitation};
use crate::bandeau;
use crate::liaison::{self, Hote, Reponse};
use crate::mesure::Releve;
use crate::saisie::Entree;
use crate::video;
use crate::vue::Vue;

/// Le port d'écoute, annoncé dans la fiche.
pub const PORT: u16 = 47900;
/// L'événement qui dit à l'interface de relire l'état.
const EVENEMENT: &str = "portail-change";
/// La clé de ce PC, dans le coffre chiffré.
const SECRET_CLE: &str = "cle-appareil";
const JOURNAL: &str = "appairage";
/// Le temps laissé à Windows pour donner les adresses du PC.
const DELAI_ADRESSES: Duration = Duration::from_secs(3);

/// Deux inconnus renvoyés à moins d'une minute d'écart ne font qu'une ligne : le journal ne se remplit pas à leur
/// demande.
const RYTHME_INCONNUS: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Genre {
    Appairage,
    Session,
}

/// La session en cours : une seule à la fois sur ce PC.
struct Active {
    /// La souris et le clavier sont accordés.
    controle: bool,
    /// La clé du PC en face : oublier ce PC coupe la session.
    cle: String,
    nom: String,
    /// Vrai si l'autre PC est venu chez toi.
    recue: bool,
    /// Absente le temps que la réponse parte.
    connexion: Option<Connection>,
}

/// Ta réponse à une demande.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choix {
    Refus,
    Voir,
    Controler,
}

/// Une demande en attente de ta réponse.
struct EnCours {
    genre: Genre,
    numero: u32,
    nom: String,
    empreinte: String,
    reponse: Option<oneshot::Sender<Choix>>,
}

/// Ce que partagent les commandes et la réception.
struct Coeur {
    app: AppHandle,
    dossier: Dossier,
    cle: SecretKey,
    guichet: Mutex<Guichet>,
    appareils: Mutex<Appareils>,
    demande: Mutex<Option<EnCours>>,
    numero: AtomicU32,
    session: Mutex<Option<Active>>,
    dernier_inconnu: Mutex<Option<Instant>>,
    /// L'écran de l'autre PC, quand c'est toi qui regardes.
    vue: Vue,
}

/// L'état de l'appli, rangé dans Tauri.
#[derive(Default)]
pub struct Portail {
    coeur: OnceLock<Arc<Coeur>>,
    reception: tokio::sync::Mutex<Option<Endpoint>>,
}

#[derive(Serialize)]
pub struct DemandeVue {
    genre: Genre,
    numero: u32,
    nom: String,
    empreinte: String,
}

#[derive(Serialize)]
pub struct SessionVue {
    nom: String,
    recue: bool,
    controle: bool,
}

/// Ce que montre le bandeau.
#[derive(Serialize)]
pub struct Visiteur {
    nom: String,
    controle: bool,
}

#[derive(Serialize)]
pub struct AppareilVu {
    cle: String,
    nom: String,
    empreinte: String,
    /// Secondes depuis 1970.
    ajoute: u64,
    /// Ce PC-ci sait où le joindre.
    joignable: bool,
}

/// Tout ce que montre la page.
#[derive(Serialize)]
pub struct EtatVu {
    nom: String,
    empreinte: String,
    reception: bool,
    /// Secondes restantes de l'invitation en cours.
    invitation: Option<u64>,
    demande: Option<DemandeVue>,
    session: Option<SessionVue>,
    appareils: Vec<AppareilVu>,
}

#[derive(Serialize)]
pub struct InvitationVue {
    texte: String,
    secondes: u64,
}

/// Un verrou dont un fil a paniqué reste utilisable : l'exe s'arrête de toute façon sur une panique.
fn verrou<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn nom_du_pc() -> String {
    appairage::nettoyer_nom(&std::env::var("COMPUTERNAME").unwrap_or_default())
}

fn secondes_depuis_1970() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// La clé de ce PC : relue du coffre, ou créée au premier usage.
fn cle_du_pc(dossier: &Dossier) -> Result<SecretKey, String> {
    let coffre = Coffre::du_dossier(dossier, &Dpapi);
    let gardee = coffre.lire(SECRET_CLE).map_err(|e| e.to_string())?;
    if let Some(octets) = gardee.as_deref().and_then(appairage::depuis_hexa)
        && let Ok(octets) = <[u8; 32]>::try_from(octets)
    {
        return Ok(SecretKey::from_bytes(&octets));
    }
    let neuve = SecretKey::generate();
    coffre
        .enregistrer(SECRET_CLE, &appairage::hexa(&neuve.to_bytes()))
        .map_err(|e| format!("la clé de ce PC n'a pas pu être enregistrée : {e}"))?;
    journal::consigner(dossier, JOURNAL, "clé créée pour ce PC");
    Ok(neuve)
}

impl Coeur {
    fn signaler(&self) {
        // Sans fenêtre à prévenir, rien à faire.
        let _ = self.app.emit(EVENEMENT, ());
    }

    fn noter(&self, bilan: &str) {
        journal::consigner(&self.dossier, JOURNAL, bilan);
    }

    fn retenir(&self, cle: String, nom: &str, adresses: Vec<SocketAddr>) -> Result<(), String> {
        let nom = appairage::nettoyer_nom(nom);
        let appareil = Appareil {
            cle,
            nom: nom.clone(),
            ajoute: secondes_depuis_1970(),
            adresses,
        };
        verrou(&self.appareils)
            .adopter(appareil)
            .map_err(|e| e.to_string())?;
        self.noter(&format!("PC appairé : {nom}"));
        self.signaler();
        Ok(())
    }
}

impl Coeur {
    /// Pose la question à l'écran ; faux sans réponse, ou si une autre question attend déjà.
    async fn questionner(&self, genre: Genre, cle: EndpointId, nom: &str) -> Choix {
        let numero = self.numero.fetch_add(1, Ordering::Relaxed);
        let (envoi, reponse) = oneshot::channel();
        {
            let mut demande = verrou(&self.demande);
            if demande.is_some() {
                return Choix::Refus;
            }
            *demande = Some(EnCours {
                genre,
                numero,
                nom: nom.to_owned(),
                empreinte: appairage::empreinte(&cle.to_string()),
                reponse: Some(envoi),
            });
        }
        let _retrait = Retrait(self, numero);
        self.signaler();
        fenetre::ramener(&self.app);
        reponse.await.unwrap_or(Choix::Refus)
    }

    /// Quelqu'un contrôle-t-il ce PC ? Il pourrait alors répondre à ta place aux demandes.
    fn controle_recu(&self) -> bool {
        verrou(&self.session)
            .as_ref()
            .is_some_and(|s| s.recue && s.controle)
    }

    /// Attend la fin de la session, puis retire tout ce qui l'annonçait.
    async fn suivre_session(&self, connexion: Connection) {
        let deja_coupee = {
            let mut session = verrou(&self.session);
            match session.as_mut() {
                Some(active) => {
                    active.connexion = Some(connexion.clone());
                    false
                }
                // Coupée pendant que la réponse partait.
                None => true,
            }
        };
        if deja_coupee {
            connexion.close(0u32.into(), b"");
        }
        self.signaler();
        connexion.closed().await;
        let finie = verrou(&self.session).take();
        if let Some(active) = finie {
            self.noter(&format!("session terminée : {}", active.nom));
            if active.recue {
                bandeau::retirer(&self.app);
            }
        }
        self.signaler();
    }

    /// Coupe la session en cours, s'il y en a une.
    fn couper(&self) {
        let active = {
            let mut session = verrou(&self.session);
            match session.as_ref() {
                // `suivre_session` fait le ménage quand la liaison se ferme.
                Some(active) if active.connexion.is_some() => {
                    if let Some(connexion) = active.connexion.as_ref() {
                        connexion.close(0u32.into(), b"");
                    }
                    None
                }
                _ => session.take(),
            }
        };
        if let Some(active) = active {
            self.noter(&format!("session terminée : {}", active.nom));
            bandeau::retirer(&self.app);
            self.signaler();
        }
    }
}

/// La réception côté appli : les décisions passent par ici.
struct Reception(Arc<Coeur>);

/// Retire la demande de l'écran quand elle n'attend plus de réponse (délai passé, liaison coupée).
struct Retrait<'a>(&'a Coeur, u32);

impl Drop for Retrait<'_> {
    fn drop(&mut self) {
        let mut demande = verrou(&self.0.demande);
        if demande.as_ref().is_some_and(|d| d.numero == self.1) {
            *demande = None;
        }
        drop(demande);
        self.0.signaler();
    }
}

impl Hote for Reception {
    fn connu(&self, cle: &EndpointId) -> bool {
        verrou(&self.0.appareils).trouver(&cle.to_string()).is_some()
    }

    fn presenter(&self, secret: &[u8; 32]) -> bool {
        let accepte = verrou(&self.0.guichet).presenter(secret, Instant::now());
        if !accepte {
            self.0
                .noter("demande refusée : invitation inconnue, périmée ou déjà utilisée");
        }
        self.0.signaler();
        accepte
    }

    async fn demander(&self, cle: EndpointId, nom: &str) -> bool {
        let nom = appairage::nettoyer_nom(nom);
        // Pendant un contrôle à distance, personne d'autre ne s'appaire : l'accord pourrait venir de là-bas.
        let accord =
            !self.0.controle_recu() && self.0.questionner(Genre::Appairage, cle, &nom).await != Choix::Refus;
        if !accord {
            self.0.noter(&format!("appairage refusé : {nom}"));
        }
        accord
    }

    async fn demander_session(&self, cle: EndpointId) -> Option<bool> {
        let coeur = &*self.0;
        // Le nom retenu à l'appairage, pas celui que l'autre annonce aujourd'hui.
        let nom = verrou(&coeur.appareils)
            .trouver(&cle.to_string())
            .map(|a| a.nom.clone())?;
        coeur.noter(&format!("session demandée par {nom}"));
        let choix = if verrou(&coeur.session).is_some() {
            Choix::Refus
        } else {
            coeur.questionner(Genre::Session, cle, &nom).await
        };
        if choix == Choix::Refus {
            coeur.noter(&format!("session refusée : {nom}"));
            return None;
        }
        let controle = choix == Choix::Controler;
        // Inscrite avant le bandeau, qui y lit le nom à afficher.
        {
            let mut session = verrou(&coeur.session);
            if session.is_some() {
                return None;
            }
            *session = Some(Active {
                controle,
                cle: cle.to_string(),
                nom: nom.clone(),
                recue: true,
                connexion: None,
            });
        }
        if !bandeau::montrer(&coeur.app).await {
            *verrou(&coeur.session) = None;
            coeur.noter(&format!("session refusée : le bandeau ne s'affiche pas ({nom})"));
            coeur.signaler();
            return None;
        }
        let droit = if controle { "contrôle" } else { "voir seulement" };
        coeur.noter(&format!("session acceptée ({droit}) : {nom}"));
        coeur.signaler();
        Some(controle)
    }

    async fn tenir(&self, _cle: EndpointId, connexion: Connection, controle: bool) {
        // L'écran ne part qu'ici : après l'accord, et pour cette liaison seulement.
        tokio::join!(
            video::emettre(connexion.clone(), controle),
            self.0.suivre_session(connexion)
        );
    }

    fn inconnu(&self) {
        let mut dernier = verrou(&self.0.dernier_inconnu);
        if dernier.is_none_or(|d| d.elapsed() >= RYTHME_INCONNUS) {
            *dernier = Some(Instant::now());
            drop(dernier);
            self.0.noter("connexion refusée : PC inconnu");
        }
    }

    fn adopter(&self, cle: EndpointId, nom: &str) -> bool {
        match self.0.retenir(cle.to_string(), nom, Vec::new()) {
            Ok(()) => true,
            Err(e) => {
                self.0.noter(&e);
                false
            }
        }
    }

    fn nom(&self) -> String {
        nom_du_pc()
    }
}

/// Les adresses privées de ce PC, une fois que Windows les a données.
async fn adresses_locales(point: &Endpoint) -> Vec<SocketAddr> {
    let mut suivi = point.watch_addr();
    let fin = Instant::now() + DELAI_ADRESSES;
    loop {
        let adresses: Vec<SocketAddr> = suivi
            .get()
            .ip_addrs()
            .filter(|a| appairage::est_privee(a.ip()))
            .take(appairage::ADRESSES_MAX)
            .copied()
            .collect();
        let reste = fin.saturating_duration_since(Instant::now());
        if !adresses.is_empty() || reste.is_zero() {
            return adresses;
        }
        if !matches!(tokio::time::timeout(reste, suivi.updated()).await, Ok(Ok(_))) {
            return adresses;
        }
    }
}

impl Portail {
    fn coeur(&self, app: &AppHandle, dossier: &Dossier) -> Result<Arc<Coeur>, String> {
        if let Some(coeur) = self.coeur.get() {
            return Ok(coeur.clone());
        }
        let cle = cle_du_pc(dossier)?;
        let (appareils, ecarte) = Appareils::charger(dossier.racine().join("appareils.json"));
        if ecarte.is_some() {
            journal::consigner(
                dossier,
                JOURNAL,
                "appareils.json illisible : mis de côté, la liste repart à vide",
            );
        }
        let coeur = Coeur {
            app: app.clone(),
            dossier: dossier.clone(),
            cle,
            guichet: Mutex::default(),
            appareils: Mutex::new(appareils),
            demande: Mutex::default(),
            numero: AtomicU32::new(1),
            session: Mutex::default(),
            dernier_inconnu: Mutex::default(),
            vue: Vue::default(),
        };
        Ok(self.coeur.get_or_init(|| Arc::new(coeur)).clone())
    }

    pub async fn etat(&self, app: &AppHandle, dossier: &Dossier) -> Result<EtatVu, String> {
        let coeur = self.coeur(app, dossier)?;
        let reception = self.reception.lock().await.is_some();
        let invitation = verrou(&coeur.guichet).reste(Instant::now()).map(|d| d.as_secs());
        let session = verrou(&coeur.session).as_ref().map(|s| SessionVue {
            nom: s.nom.clone(),
            recue: s.recue,
            controle: s.controle,
        });
        let demande = verrou(&coeur.demande).as_ref().map(|d| DemandeVue {
            genre: d.genre,
            numero: d.numero,
            nom: d.nom.clone(),
            empreinte: d.empreinte.clone(),
        });
        let appareils = verrou(&coeur.appareils)
            .liste()
            .iter()
            .map(|a| AppareilVu {
                cle: a.cle.clone(),
                nom: a.nom.clone(),
                empreinte: appairage::empreinte(&a.cle),
                ajoute: a.ajoute,
                joignable: !a.adresses.is_empty(),
            })
            .collect();
        Ok(EtatVu {
            nom: nom_du_pc(),
            empreinte: appairage::empreinte(&coeur.cle.public().to_string()),
            reception,
            invitation,
            demande,
            session,
            appareils,
        })
    }

    /// Écoute le réseau local, si ce n'est pas déjà fait. Sans invitation, seuls les PC appairés obtiennent une
    /// réponse.
    async fn ecouter(&self, coeur: &Arc<Coeur>) -> Result<Endpoint, String> {
        let mut reception = self.reception.lock().await;
        if let Some(point) = reception.as_ref() {
            return Ok(point.clone());
        }
        let adresse = SocketAddr::from((Ipv4Addr::UNSPECIFIED, PORT));
        let point = liaison::point_d_acces(coeur.cle.clone(), adresse)
            .await
            .map_err(|e| e.to_string())?;
        tauri::async_runtime::spawn(liaison::servir(point.clone(), Arc::new(Reception(coeur.clone()))));
        coeur.noter("réception ouverte");
        Ok(reception.insert(point).clone())
    }

    /// Ouvre la réception pour les PC déjà appairés, sans invitation.
    pub async fn recevoir(&self, app: &AppHandle, dossier: &Dossier) -> Result<(), String> {
        let coeur = self.coeur(app, dossier)?;
        self.ecouter(&coeur).await?;
        coeur.signaler();
        Ok(())
    }

    /// Ouvre la réception si elle ne l'est pas, puis une invitation neuve.
    pub async fn inviter(&self, app: &AppHandle, dossier: &Dossier) -> Result<InvitationVue, String> {
        let coeur = self.coeur(app, dossier)?;
        if coeur.controle_recu() {
            return Err("pas d'invitation pendant qu'un autre PC contrôle celui-ci".to_owned());
        }
        let point = self.ecouter(&coeur).await?;
        let adresses = adresses_locales(&point).await;
        if adresses.is_empty() {
            return Err("ce PC n'a aucune adresse de réseau local : vérifie qu'il est connecté".to_owned());
        }
        // Une clé neuve, jamais utilisée comme clé, sert de source d'aléa pour le secret.
        let secret = SecretKey::generate().to_bytes();
        verrou(&coeur.guichet).ouvrir(secret, Instant::now());
        coeur.noter("invitation créée");
        let invitation = Invitation {
            cle: coeur.cle.public(),
            secret,
            adresses,
        };
        Ok(InvitationVue {
            texte: invitation.texte(),
            secondes: appairage::VALIDITE.as_secs(),
        })
    }

    pub async fn arreter(&self, app: &AppHandle, dossier: &Dossier) -> Result<(), String> {
        let coeur = self.coeur(app, dossier)?;
        let point = self.reception.lock().await.take();
        verrou(&coeur.guichet).fermer();
        // Abandonner la demande en cours répond « non ».
        *verrou(&coeur.demande) = None;
        // Ne plus recevoir coupe aussi la session reçue.
        if verrou(&coeur.session).as_ref().is_some_and(|s| s.recue) {
            coeur.couper();
        }
        if let Some(point) = point {
            point.close().await;
            coeur.noter("réception fermée");
        }
        coeur.signaler();
        Ok(())
    }

    pub fn repondre(
        &self,
        app: &AppHandle,
        dossier: &Dossier,
        numero: u32,
        accepte: bool,
        controle: bool,
    ) -> Result<(), String> {
        let coeur = self.coeur(app, dossier)?;
        let envoi = verrou(&coeur.demande)
            .as_mut()
            .filter(|d| d.numero == numero)
            .and_then(|d| d.reponse.take());
        let choix = match (accepte, controle) {
            (false, _) => Choix::Refus,
            (true, false) => Choix::Voir,
            (true, true) => Choix::Controler,
        };
        match envoi.map(|e| e.send(choix)) {
            Some(Ok(())) => Ok(()),
            _ => Err("cette demande n'attend plus de réponse".to_owned()),
        }
    }

    /// Colle une invitation reçue : rend le nom du PC appairé.
    pub async fn rejoindre(&self, app: &AppHandle, dossier: &Dossier, texte: &str) -> Result<String, String> {
        let coeur = self.coeur(app, dossier)?;
        let invitation = Invitation::lire(texte).map_err(|e| e.to_string())?;
        if invitation.cle == coeur.cle.public() {
            return Err("c'est l'invitation de ce PC : colle-la sur l'autre".to_owned());
        }
        // Réseau local seulement : une adresse publique dans l'invitation n'est jamais jointe.
        let adresses: Vec<SocketAddr> = invitation
            .adresses
            .iter()
            .copied()
            .filter(|a| appairage::est_privee(a.ip()))
            .collect();
        if adresses.is_empty() {
            return Err("cette invitation ne contient aucune adresse de réseau local".to_owned());
        }
        let reponse = self
            .joindre(&coeur, invitation.cle, &adresses, Some(invitation.secret))
            .await?;
        match reponse {
            Reponse::Accepte { nom, .. } => {
                let nom = appairage::nettoyer_nom(&nom);
                coeur.retenir(invitation.cle.to_string(), &nom, adresses)?;
                Ok(nom)
            }
            Reponse::Refuse => Err("la personne devant l'autre PC a refusé, ou n'a pas répondu".to_owned()),
        }
    }

    /// Vérifie qu'un PC appairé répond et nous reconnaît.
    pub async fn tester(&self, app: &AppHandle, dossier: &Dossier, cle: &str) -> Result<String, String> {
        let coeur = self.coeur(app, dossier)?;
        let appareil = verrou(&coeur.appareils)
            .trouver(cle)
            .cloned()
            .ok_or("cet appareil n'est plus dans la liste")?;
        let identite: EndpointId = appareil
            .cle
            .parse()
            .map_err(|_| "la clé de cet appareil est abîmée")?;
        match self.joindre(&coeur, identite, &appareil.adresses, None).await? {
            Reponse::Accepte { .. } => Ok(format!("{} répond et reconnaît ce PC.", appareil.nom)),
            Reponse::Refuse => Err(format!("{} a refusé la liaison.", appareil.nom)),
        }
    }

    async fn joindre(
        &self,
        coeur: &Coeur,
        cle: EndpointId,
        adresses: &[SocketAddr],
        secret: Option<[u8; 32]>,
    ) -> Result<Reponse, String> {
        let local = SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0));
        let point = liaison::point_d_acces(coeur.cle.clone(), local)
            .await
            .map_err(|e| e.to_string())?;
        let cible = EndpointAddr::from_parts(cle, adresses.iter().copied().map(TransportAddr::Ip));
        let reponse = liaison::se_presenter(&point, cible, secret, &nom_du_pc()).await;
        point.close().await;
        reponse.map_err(|e| e.to_string())
    }

    /// Ouvre une session sur un PC appairé, après son accord.
    pub async fn ouvrir(&self, app: &AppHandle, dossier: &Dossier, cle: &str) -> Result<String, String> {
        let coeur = self.coeur(app, dossier)?;
        let appareil = verrou(&coeur.appareils)
            .trouver(cle)
            .cloned()
            .ok_or("cet appareil n'est plus dans la liste")?;
        let identite: EndpointId = appareil
            .cle
            .parse()
            .map_err(|_| "la clé de cet appareil est abîmée")?;
        if verrou(&coeur.session).is_some() {
            return Err("une session est déjà en cours : coupe-la d'abord".to_owned());
        }
        let local = SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0));
        let point = liaison::point_d_acces(coeur.cle.clone(), local)
            .await
            .map_err(|e| e.to_string())?;
        let cible =
            EndpointAddr::from_parts(identite, appareil.adresses.iter().copied().map(TransportAddr::Ip));
        let reponse = liaison::ouvrir_session(&point, cible, &nom_du_pc()).await;
        let (connexion, controle) = match reponse {
            Ok(Some(accorde)) => accorde,
            Ok(None) => {
                point.close().await;
                return Err(format!("{} a refusé, ou n'a pas répondu", appareil.nom));
            }
            Err(e) => {
                point.close().await;
                return Err(e.to_string());
            }
        };
        let occupe = {
            let mut session = verrou(&coeur.session);
            if session.is_some() {
                true
            } else {
                *session = Some(Active {
                    controle,
                    cle: appareil.cle.clone(),
                    nom: appareil.nom.clone(),
                    recue: false,
                    connexion: None,
                });
                false
            }
        };
        if occupe {
            connexion.close(0u32.into(), b"");
            point.close().await;
            return Err("une session est déjà en cours : coupe-la d'abord".to_owned());
        }
        coeur.noter(&format!("session ouverte avec {}", appareil.nom));
        let suivi = coeur.clone();
        // Le point d'accès vit aussi longtemps que la session.
        tauri::async_runtime::spawn(async move {
            tokio::join!(
                suivi.vue.suivre(connexion.clone(), controle),
                suivi.suivre_session(connexion)
            );
            point.close().await;
        });
        coeur.signaler();
        Ok(format!("Session ouverte avec {}.", appareil.nom))
    }

    /// La fenêtre est prête à recevoir l'écran de l'autre PC.
    pub fn regarder(
        &self,
        app: &AppHandle,
        dossier: &Dossier,
        canal: Channel<InvokeResponseBody>,
    ) -> Result<(), String> {
        self.coeur(app, dossier)?.vue.brancher(canal);
        Ok(())
    }

    /// La souris et le clavier de la personne qui contrôle.
    pub fn saisir(&self, entrees: &[Entree]) {
        if let Some(coeur) = self.coeur.get() {
            coeur.vue.saisir(entrees);
        }
    }

    /// La fenêtre a affiché une image : une autre peut lui être remise.
    pub fn image_affichee(&self, sonde: Option<u32>) {
        if let Some(coeur) = self.coeur.get() {
            coeur.vue.affichee(sonde);
        }
    }

    /// Le délai et le débit de la session regardée, pour la mesure à l'écran.
    pub fn mesurer(&self) -> Option<Releve> {
        self.coeur.get()?.vue.mesurer()
    }

    pub fn couper(&self, app: &AppHandle, dossier: &Dossier) -> Result<(), String> {
        self.coeur(app, dossier)?.couper();
        Ok(())
    }

    /// Coupe sans rien lire : à la fermeture d'une fenêtre.
    pub fn couper_si_ouverte(&self) {
        if let Some(coeur) = self.coeur.get() {
            coeur.couper();
        }
    }

    /// Le PC connecté à celui-ci, pour le bandeau.
    pub fn visiteur(&self) -> Option<Visiteur> {
        let coeur = self.coeur.get()?;
        let session = verrou(&coeur.session);
        session.as_ref().filter(|s| s.recue).map(|s| Visiteur {
            nom: s.nom.clone(),
            controle: s.controle,
        })
    }

    pub fn oublier(&self, app: &AppHandle, dossier: &Dossier, cle: &str) -> Result<(), String> {
        let coeur = self.coeur(app, dossier)?;
        let nom = {
            let mut appareils = verrou(&coeur.appareils);
            let nom = appareils
                .trouver(cle)
                .map(|a| a.nom.clone())
                .ok_or("cet appareil n'est plus dans la liste")?;
            appareils.oublier(cle).map_err(|e| e.to_string())?;
            nom
        };
        coeur.noter(&format!("PC oublié : {nom}"));
        // Un PC oublié ne reste pas connecté.
        if verrou(&coeur.session).as_ref().is_some_and(|s| s.cle == cle) {
            coeur.couper();
        }
        coeur.signaler();
        Ok(())
    }
}
