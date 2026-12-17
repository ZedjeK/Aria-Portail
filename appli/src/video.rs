//! Les images d'une session sur la liaison : leur format, leur envoi par le PC regardé et leur réception. La capture
//! est dans [`crate::capture`] ; rien ne part tant que la session n'est pas acceptée.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use iroh::endpoint::{Connection, RecvStream};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::capture;
use crate::saisie::{self, Entree, Mains, Pilote};

/// Au-delà, l'image annoncée est tenue pour hostile et la réception s'arrête.
const IMAGE_MAX: usize = 16 * 1024 * 1024;
/// La plus grande largeur et hauteur que l'encodeur H.264 matériel accepte.
const COTE_MAX: u32 = 4096;
/// Images en attente d'envoi : au-delà, la capture attend au lieu d'empiler du retard.
const EN_ATTENTE: usize = 2;

/// Une image encodée en H.264 (Annex B).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// Complète : le décodeur peut commencer par elle.
    pub cle: bool,
    /// Chez le PC regardé : la question de délai à laquelle cette image répond.
    pub repond: Option<u32>,
    pub octets: Vec<u8>,
}

/// Ce que reçoit le PC qui regarde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bloc {
    Image(Image),
    /// L'autre PC ne peut pas envoyer son écran, et dit pourquoi.
    Erreur(String),
    /// Vrai tant que la fenêtre active là-bas refuse la souris et le clavier à distance.
    Reservee(bool),
    /// L'image suivante répond à cette question de délai.
    Sonde(u32),
}

const SUITE: u8 = 0;
const CLE: u8 = 1;
const ERREUR: u8 = 2;
const RESERVEE: u8 = 3;
const SONDE: u8 = 4;

/// Le premier octet d'un flux ouvert par celui qui regarde : ce qu'il porte.
const FLUX_CLE: u8 = 1;
const FLUX_SAISIE: u8 = 2;
/// Suivi du numéro de la question, sur quatre octets.
const FLUX_SONDE: u8 = 3;
/// Gestes en attente d'être joués : au-delà, la liaison patiente.
const GESTES_EN_ATTENTE: usize = 256;
/// Le temps que Windows amène au premier plan la fenêtre qu'un clic vient de désigner.
const DELAI_ACTIVATION: Duration = Duration::from_millis(60);

/// Les ordres donnés à la capture depuis la liaison.
#[derive(Default)]
pub struct Ordres {
    pub arret: AtomicBool,
    /// L'autre côté demande une image complète.
    pub cle: AtomicBool,
    /// La question de délai en attente d'une image ; zéro quand il n'y en a pas.
    pub sonde: AtomicU32,
}

/// La taille envoyée : paire, et réduite si l'écran dépasse ce que l'encodeur accepte.
pub fn taille_encodee(largeur: u32, hauteur: u32) -> (u32, u32) {
    let plus_grand = largeur.max(hauteur);
    let reduire = |cote: u32| {
        let reduit = if plus_grand > COTE_MAX {
            u64::from(cote) * u64::from(COTE_MAX) / u64::from(plus_grand)
        } else {
            u64::from(cote)
        };
        u32::try_from(reduit).unwrap_or(COTE_MAX) & !1
    };
    (reduire(largeur).max(2), reduire(hauteur).max(2))
}

/// Une image « Annex B » contient-elle un jeu de paramètres (SPS) ?
pub fn a_un_sps(octets: &[u8]) -> bool {
    octets
        .windows(4)
        .any(|f| matches!(f, [0, 0, 1, n] if n & 0x1f == 7))
}

fn entete(genre: u8, longueur: usize) -> Option<[u8; 5]> {
    let [a, b, c, d] = u32::try_from(longueur).ok()?.to_be_bytes();
    Some([a, b, c, d, genre])
}

/// Relit un en-tête : le genre et la longueur annoncée, ou rien si le message n'est pas acceptable.
fn lire_entete([a, b, c, d, genre]: [u8; 5]) -> Option<(u8, usize)> {
    let longueur = usize::try_from(u32::from_be_bytes([a, b, c, d])).ok()?;
    (longueur <= IMAGE_MAX && genre <= SONDE).then_some((genre, longueur))
}

/// Ce que le PC regardé envoie à celui qui regarde.
enum Sortant {
    Image(Image),
    Erreur(String),
    Reservee(bool),
}

/// Les messages à écrire pour un envoi : le numéro d'une question part juste avant l'image qui y répond.
fn messages(sortant: Sortant) -> Vec<(u8, Vec<u8>)> {
    match sortant {
        Sortant::Image(image) => {
            let genre = if image.cle { CLE } else { SUITE };
            let question = image.repond.map(|n| (SONDE, n.to_be_bytes().to_vec()));
            question.into_iter().chain([(genre, image.octets)]).collect()
        }
        Sortant::Erreur(raison) => vec![(ERREUR, raison.into_bytes())],
        Sortant::Reservee(oui) => vec![(RESERVEE, vec![u8::from(oui)])],
    }
}

/// Ce que dit un message reçu ; rien s'il est mal formé.
fn lire_bloc(genre: u8, contenu: Vec<u8>) -> Option<Bloc> {
    Some(match genre {
        ERREUR => Bloc::Erreur(String::from_utf8_lossy(&contenu).chars().take(300).collect()),
        RESERVEE => Bloc::Reservee(contenu.first() == Some(&1)),
        SONDE => Bloc::Sonde(u32::from_be_bytes(contenu.try_into().ok()?)),
        SUITE | CLE => Bloc::Image(Image {
            cle: genre == CLE,
            repond: None,
            octets: contenu,
        }),
        _ => return None,
    })
}

/// Joue les gestes reçus, sur son propre fil, et prévient quand la fenêtre active les refuse. Quand la file se ferme,
/// tout ce qui était enfoncé est relâché.
fn jouer<P: Pilote>(pilote: P, mut gestes: mpsc::Receiver<Entree>, avis: mpsc::Sender<Sortant>) {
    let mut mains = Mains::new(pilote);
    let mut reservee = false;
    while let Some(geste) = gestes.blocking_recv() {
        mains.jouer(geste);
        // Un clic ou une frappe dit à quelle fenêtre on s'adresse : inutile de vérifier à chaque mouvement.
        if matches!(
            geste,
            Entree::Bouton { enfonce: false, .. } | Entree::Texte { .. } | Entree::Raccourci { .. }
        ) {
            std::thread::sleep(DELAI_ACTIVATION);
            let maintenant = saisie::fenetre_active_reservee();
            if maintenant != reservee {
                reservee = maintenant;
                // La session est peut-être finie : personne à prévenir.
                let _ = avis.blocking_send(Sortant::Reservee(reservee));
            }
        }
    }
}

/// Lit les gestes d'un flux jusqu'à sa fin. Faux si l'autre envoie autre chose que des gestes.
async fn lire_gestes(mut flux: RecvStream, gestes: mpsc::Sender<Entree>) -> bool {
    loop {
        let mut genre = [0u8; 1];
        if flux.read_exact(&mut genre).await.is_err() {
            return true;
        }
        let [genre] = genre;
        let Some(longueur) = saisie::longueur(genre) else {
            return false;
        };
        let mut tampon = [0u8; 4];
        let Some(contenu) = tampon.get_mut(..longueur) else {
            return false;
        };
        if flux.read_exact(contenu).await.is_err() {
            return true;
        }
        let Some(geste) = Entree::lire(genre, contenu) else {
            return false;
        };
        if gestes.send(geste).await.is_err() {
            return true;
        }
    }
}

/// Envoie l'écran de ce PC sur une session acceptée, jusqu'à sa fin. La souris et le clavier de l'autre ne sont lus
/// que si `controle` a été accordé ici.
pub async fn emettre(connexion: Connection, controle: bool) {
    let Ok(mut envoi) = connexion.open_uni().await else {
        return;
    };
    let ordres = Arc::new(Ordres::default());
    let (file, mut recue) = mpsc::channel::<Sortant>(EN_ATTENTE);
    let (pour_la_capture, images) = (ordres.clone(), file.clone());
    std::thread::spawn(move || {
        let resultat = capture::diffuser(&pour_la_capture, |image| {
            images.blocking_send(Sortant::Image(image)).is_ok()
        });
        if let Err(raison) = resultat {
            // La session est peut-être déjà finie : personne à prévenir.
            let _ = images.blocking_send(Sortant::Erreur(raison));
        }
    });
    // Sans le droit de contrôler, il n'existe ni fil de saisie ni file : un geste reçu n'a nulle part où aller.
    let mut gestes = controle.then(|| {
        let (gestes, a_jouer) = mpsc::channel(GESTES_EN_ATTENTE);
        std::thread::spawn(move || jouer(saisie::PiloteWindows, a_jouer, file));
        gestes
    });
    let ouverts = connexion.clone();
    let demandes = ordres.clone();
    let flux = async move {
        // Les lectures en cours sont abandonnées avec ce bloc : la file des gestes se ferme alors, et tout est
        // relâché.
        let mut lectures = JoinSet::new();
        while let Ok(mut flux) = ouverts.accept_uni().await {
            let mut genre = [0u8; 1];
            if flux.read_exact(&mut genre).await.is_err() {
                continue;
            }
            match genre {
                [FLUX_CLE] => demandes.cle.store(true, Ordering::Relaxed),
                [FLUX_SONDE] => {
                    let mut numero = [0u8; 4];
                    if flux.read_exact(&mut numero).await.is_ok() {
                        demandes
                            .sonde
                            .store(u32::from_be_bytes(numero), Ordering::Relaxed);
                    }
                }
                // Un seul flux de gestes par session.
                [FLUX_SAISIE] => {
                    if let Some(gestes) = gestes.take() {
                        let connexion = ouverts.clone();
                        lectures.spawn(async move {
                            if !lire_gestes(flux, gestes).await {
                                connexion.close(0u32.into(), b"");
                            }
                        });
                    }
                }
                _ => {}
            }
        }
    };
    let envois = async {
        'envoi: while let Some(sortant) = recue.recv().await {
            for (genre, octets) in messages(sortant) {
                let Some(entete) = entete(genre, octets.len()) else {
                    break 'envoi;
                };
                if envoi.write_all(&entete).await.is_err() || envoi.write_all(&octets).await.is_err() {
                    break 'envoi;
                }
            }
        }
    };
    tokio::select! {
        () = envois => {}
        () = flux => {}
        _ = connexion.closed() => {}
    }
    // La coupure arrête la capture sur-le-champ.
    ordres.arret.store(true, Ordering::Relaxed);
}

/// Reçoit l'écran de l'autre PC et le remet à `puits`, jusqu'à la fin de la session ou à ce que le puits se ferme.
pub async fn recevoir(connexion: Connection, puits: mpsc::Sender<Bloc>) {
    let Ok(mut flux) = connexion.accept_uni().await else {
        return;
    };
    loop {
        let mut octets = [0u8; 5];
        if flux.read_exact(&mut octets).await.is_err() {
            return;
        }
        let Some((genre, longueur)) = lire_entete(octets) else {
            connexion.close(0u32.into(), b"");
            return;
        };
        let mut contenu = vec![0u8; longueur];
        if flux.read_exact(&mut contenu).await.is_err() {
            return;
        }
        let Some(bloc) = lire_bloc(genre, contenu) else {
            connexion.close(0u32.into(), b"");
            return;
        };
        if puits.send(bloc).await.is_err() {
            return;
        }
    }
}

/// Demande à l'autre côté une image complète : le décodeur vient de repartir de zéro.
pub async fn demander_image_cle(connexion: &Connection) {
    if let Ok(mut demande) = connexion.open_uni().await
        && demande.write_all(&[FLUX_CLE]).await.is_ok()
    {
        // Une demande perdue avec la session n'a plus d'objet.
        let _ = demande.finish();
    }
}

/// Pose une question de délai : la prochaine image de l'autre côté portera ce numéro.
pub async fn demander_sonde(connexion: &Connection, numero: u32) {
    let [a, b, c, d] = numero.to_be_bytes();
    if let Ok(mut demande) = connexion.open_uni().await
        && demande.write_all(&[FLUX_SONDE, a, b, c, d]).await.is_ok()
    {
        // Une question perdue avec la session n'a plus d'objet.
        let _ = demande.finish();
    }
}

/// Ouvre le flux des gestes et y envoie ceux de la file, jusqu'à la fin de la session.
pub async fn envoyer_gestes(connexion: Connection, mut gestes: mpsc::Receiver<Entree>) {
    let Ok(mut flux) = connexion.open_uni().await else {
        return;
    };
    if flux.write_all(&[FLUX_SAISIE]).await.is_err() {
        return;
    }
    while let Some(geste) = gestes.recv().await {
        if flux.write_all(&geste.octets()).await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_taille_envoyee_est_paire_et_tient_dans_l_encodeur() {
        assert_eq!(taille_encodee(1920, 1080), (1920, 1080));
        assert_eq!(taille_encodee(3440, 1440), (3440, 1440));
        assert_eq!(taille_encodee(1365, 767), (1364, 766));
        assert_eq!(taille_encodee(5120, 1440), (4096, 1152));
        assert_eq!(taille_encodee(2160, 7680), (1152, 4096));
        assert_eq!(taille_encodee(0, 0), (2, 2));
    }

    #[test]
    fn le_jeu_de_parametres_se_reconnait() {
        assert!(a_un_sps(&[0, 0, 0, 1, 0x67, 0x64]));
        assert!(!a_un_sps(&[0, 0, 0, 1, 0x65, 0x88]));
        assert!(!a_un_sps(&[0, 0, 1]));
    }

    #[test]
    fn un_en_tete_demesure_ou_inconnu_est_refuse() {
        assert_eq!(lire_entete(entete(CLE, 12).unwrap()), Some((CLE, 12)));
        assert_eq!(lire_entete(entete(CLE, IMAGE_MAX + 1).unwrap()), None);
        assert_eq!(lire_entete([0, 0, 0, 1, 9]), None);
        assert_eq!(lire_entete([0, 0, 0, 1, RESERVEE]), Some((RESERVEE, 1)));
        assert_eq!(lire_entete([0, 0, 0, 4, SONDE]), Some((SONDE, 4)));
    }

    #[test]
    fn le_numero_d_une_question_part_juste_avant_son_image() {
        let image = |repond| {
            Sortant::Image(Image {
                cle: false,
                repond,
                octets: vec![9],
            })
        };
        assert_eq!(messages(image(None)), [(SUITE, vec![9])]);
        assert_eq!(
            messages(image(Some(258))),
            [(SONDE, vec![0, 0, 1, 2]), (SUITE, vec![9])]
        );
    }

    #[test]
    fn une_question_mal_formee_est_refusee() {
        assert_eq!(lire_bloc(SONDE, vec![0, 0, 1, 2]), Some(Bloc::Sonde(258)));
        assert_eq!(lire_bloc(SONDE, vec![1, 2]), None);
        assert_eq!(lire_bloc(SONDE, vec![0; 5]), None);
    }
}
