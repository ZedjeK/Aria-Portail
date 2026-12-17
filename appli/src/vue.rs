//! L'écran de l'autre PC en route vers la fenêtre. Trois images au plus attendent d'être affichées : au-delà, la
//! liaison patiente, et le retard ne s'accumule pas.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use iroh::endpoint::Connection;
use tauri::ipc::{Channel, InvokeResponseBody};
use tokio::sync::{Notify, mpsc};

use crate::mesure::{Compteur, Releve};
use crate::saisie::Entree;
use crate::video::{self, Bloc};

const EN_VOL_MAX: u32 = 3;
/// Une fenêtre qui n'accuse plus rien depuis ce délai ne bloque pas la suite.
const SILENCE_MAX: Duration = Duration::from_secs(1);

/// Le genre en tête de chaque message à la fenêtre.
const SUITE: u8 = 0;
const CLE: u8 = 1;
const ERREUR: u8 = 2;
const RESERVEE: u8 = 3;
const SONDE: u8 = 4;
/// Gestes en attente de départ ; au-delà, ils sont perdus plutôt que joués en retard.
const GESTES_EN_ATTENTE: usize = 128;

#[derive(Default)]
struct Etat {
    canal: Option<Channel<InvokeResponseBody>>,
    en_vol: u32,
    /// Le décodeur repart de zéro : rien avant une image complète.
    attend_cle: bool,
    /// Un canal a déjà servi : le suivant doit redemander une image complète.
    servi: bool,
}

#[derive(Default)]
pub struct Vue {
    etat: Mutex<Etat>,
    change: Notify,
    /// La file des gestes de la session en cours, si le contrôle est accordé.
    gestes: Mutex<Option<mpsc::Sender<Entree>>>,
    /// La liaison de la session en cours : les questions de délai y partent.
    liaison: Mutex<Option<Connection>>,
    compteur: Mutex<Compteur>,
}

impl Vue {
    fn etat(&self) -> MutexGuard<'_, Etat> {
        self.etat.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// La fenêtre donne son canal, au début ou après avoir été reconstruite.
    pub fn brancher(&self, canal: Channel<InvokeResponseBody>) {
        {
            let mut etat = self.etat();
            etat.canal = Some(canal);
            etat.en_vol = 0;
            etat.attend_cle = true;
        }
        self.change.notify_one();
    }

    /// La fenêtre a dessiné une image ; `sonde` dit la question de délai à laquelle elle répond.
    pub fn affichee(&self, sonde: Option<u32>) {
        if let Some(numero) = sonde {
            self.compteur().revenue(numero, Instant::now());
        }
        {
            let mut etat = self.etat();
            etat.en_vol = etat.en_vol.saturating_sub(1);
        }
        self.change.notify_one();
    }

    fn compteur(&self) -> MutexGuard<'_, Compteur> {
        self.compteur.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn liaison(&self) -> MutexGuard<'_, Option<Connection>> {
        self.liaison.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Le délai et le débit de la session que tu regardes, ou rien hors session. Chaque relevé pose la question de
    /// délai suivante : sans relevé, rien ne part.
    pub fn mesurer(&self) -> Option<Releve> {
        let connexion = self.liaison().clone()?;
        let (releve, question) = self.compteur().relever(Instant::now());
        if let Some(numero) = question {
            tauri::async_runtime::spawn(async move { video::demander_sonde(&connexion, numero).await });
        }
        Some(releve)
    }

    /// Vrai si le canal attend une image complète que seul un nouvel envoi lui donnera.
    fn a_redemander(&self) -> bool {
        let mut etat = self.etat();
        let redemander = etat.attend_cle && etat.servi;
        if redemander {
            etat.servi = false;
        }
        redemander
    }

    /// Attend que la fenêtre puisse recevoir, puis lui remet le bloc.
    async fn remettre(&self, bloc: Bloc) {
        loop {
            let libre = {
                let etat = self.etat();
                etat.canal.is_some() && etat.en_vol < EN_VOL_MAX
            };
            if libre {
                break;
            }
            if tokio::time::timeout(SILENCE_MAX, self.change.notified())
                .await
                .is_err()
            {
                self.etat().en_vol = 0;
            }
        }
        let mut etat = self.etat();
        let (genre, contenu) = match bloc {
            Bloc::Image(image) => {
                if etat.attend_cle && !image.cle {
                    return;
                }
                etat.attend_cle = false;
                etat.servi = true;
                (if image.cle { CLE } else { SUITE }, image.octets)
            }
            Bloc::Erreur(raison) => (ERREUR, raison.into_bytes()),
            Bloc::Reservee(oui) => (RESERVEE, vec![u8::from(oui)]),
            Bloc::Sonde(numero) => (SONDE, numero.to_be_bytes().to_vec()),
        };
        let mut message = Vec::with_capacity(contenu.len() + 1);
        message.push(genre);
        message.extend_from_slice(&contenu);
        if let Some(canal) = etat.canal.as_ref()
            && canal.send(InvokeResponseBody::Raw(message)).is_ok()
            // La fenêtre n'accuse pas un numéro de question.
            && genre != SONDE
        {
            etat.en_vol += 1;
        }
    }

    fn file_des_gestes(&self) -> MutexGuard<'_, Option<mpsc::Sender<Entree>>> {
        self.gestes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Envoie les gestes de la personne qui contrôle ; sans effet hors d'une session qui l'accorde.
    pub fn saisir(&self, entrees: &[Entree]) {
        let file = self.file_des_gestes().clone();
        if let Some(file) = file {
            for entree in entrees {
                // File pleine : la liaison ne suit pas, le geste est perdu.
                let _ = file.try_send(*entree);
            }
        }
    }

    /// Reçoit l'écran de la session jusqu'à sa fin, et porte les gestes si le contrôle est accordé.
    pub async fn suivre(&self, connexion: Connection, controle: bool) {
        let envoi_des_gestes = controle.then(|| {
            let (file, a_envoyer) = mpsc::channel(GESTES_EN_ATTENTE);
            *self.file_des_gestes() = Some(file);
            tauri::async_runtime::spawn(video::envoyer_gestes(connexion.clone(), a_envoyer))
        });
        *self.compteur() = Compteur::default();
        *self.liaison() = Some(connexion.clone());
        // La fenêtre a pu donner son canal avant que cette tâche démarre : rien à remettre à zéro ici.
        let (puits, mut recus) = mpsc::channel(2);
        let remises = async {
            loop {
                tokio::select! {
                    bloc = recus.recv() => match bloc {
                        Some(bloc) => {
                            if let Bloc::Image(image) = &bloc {
                                self.compteur().recu(image.octets.len());
                            }
                            self.remettre(bloc).await;
                        }
                        None => break,
                    },
                    () = self.change.notified() => {}
                }
                // Après un nouveau canal, seul un nouvel envoi donnera une image complète.
                if self.a_redemander() {
                    video::demander_image_cle(&connexion).await;
                }
            }
        };
        tokio::select! {
            () = video::recevoir(connexion.clone(), puits) => {}
            () = remises => {}
            _ = connexion.closed() => {}
        }
        *self.etat() = Etat::default();
        *self.file_des_gestes() = None;
        *self.liaison() = None;
        if let Some(envoi) = envoi_des_gestes {
            envoi.abort();
        }
    }
}
