//! Les images d'une session sur la liaison : leur format, leur envoi par le PC regardé et leur réception. La capture
//! est dans [`crate::capture`] ; rien ne part tant que la session n'est pas acceptée.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iroh::endpoint::Connection;
use tokio::sync::mpsc;

use crate::capture;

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
    pub octets: Vec<u8>,
}

/// Ce que reçoit le PC qui regarde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bloc {
    Image(Image),
    /// L'autre PC ne peut pas envoyer son écran, et dit pourquoi.
    Erreur(String),
}

const SUITE: u8 = 0;
const CLE: u8 = 1;
const ERREUR: u8 = 2;

/// Les ordres donnés à la capture depuis la liaison.
#[derive(Default)]
pub struct Ordres {
    pub arret: AtomicBool,
    /// L'autre côté demande une image complète.
    pub cle: AtomicBool,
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
    (longueur <= IMAGE_MAX && genre <= ERREUR).then_some((genre, longueur))
}

/// Envoie l'écran de ce PC sur une session acceptée, jusqu'à sa fin. L'autre côté peut demander une image complète.
pub async fn emettre(connexion: Connection) {
    let Ok(mut envoi) = connexion.open_uni().await else {
        return;
    };
    let ordres = Arc::new(Ordres::default());
    let (file, mut recue) = mpsc::channel::<Result<Image, String>>(EN_ATTENTE);
    let pour_la_capture = ordres.clone();
    std::thread::spawn(move || {
        let resultat = capture::diffuser(&pour_la_capture, |image| file.blocking_send(Ok(image)).is_ok());
        if let Err(raison) = resultat {
            // La session est peut-être déjà finie : personne à prévenir.
            let _ = file.blocking_send(Err(raison));
        }
    });
    // Chaque flux à sens unique ouvert par l'autre côté demande une image complète.
    let demandes = {
        let (connexion, ordres) = (connexion.clone(), ordres.clone());
        tokio::spawn(async move {
            while let Ok(mut demande) = connexion.accept_uni().await {
                if demande.read_to_end(8).await.is_ok() {
                    ordres.cle.store(true, Ordering::Relaxed);
                }
            }
        })
    };
    let envois = async {
        while let Some(message) = recue.recv().await {
            let (genre, octets) = match message {
                Ok(image) => (if image.cle { CLE } else { SUITE }, image.octets),
                Err(raison) => (ERREUR, raison.into_bytes()),
            };
            let Some(entete) = entete(genre, octets.len()) else {
                break;
            };
            if envoi.write_all(&entete).await.is_err() || envoi.write_all(&octets).await.is_err() {
                break;
            }
        }
    };
    tokio::select! {
        () = envois => {}
        _ = connexion.closed() => {}
    }
    // La coupure arrête la capture sur-le-champ.
    ordres.arret.store(true, Ordering::Relaxed);
    demandes.abort();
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
        let bloc = if genre == ERREUR {
            Bloc::Erreur(String::from_utf8_lossy(&contenu).chars().take(300).collect())
        } else {
            Bloc::Image(Image {
                cle: genre == CLE,
                octets: contenu,
            })
        };
        if puits.send(bloc).await.is_err() {
            return;
        }
    }
}

/// Demande à l'autre côté une image complète : le décodeur vient de repartir de zéro.
pub async fn demander_image_cle(connexion: &Connection) {
    if let Ok(mut demande) = connexion.open_uni().await
        && demande.write_all(&[CLE]).await.is_ok()
    {
        // Une demande perdue avec la session n'a plus d'objet.
        let _ = demande.finish();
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
    }
}
