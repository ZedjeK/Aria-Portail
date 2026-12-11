//! Le bandeau d'une session reçue : une petite fenêtre au premier plan qui nomme le PC connecté et coupe. La session
//! ne démarre que si l'interface du bandeau a répondu qu'elle est affichée.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use aria_coeur::fenetre::Etat;
use tauri::window::Color;
use tauri::{AppHandle, LogicalPosition, Manager, Theme, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::oneshot;

/// L'étiquette de la fenêtre : main.ts y monte le bandeau, et sa capacité ne vaut que pour elle.
pub const FENETRE: &str = "bandeau";
const LARGEUR: f64 = 520.0;
const HAUTEUR: f64 = 64.0;
/// Le temps laissé à l'interface pour s'afficher ; au-delà, la session est refusée.
const DELAI_AFFICHAGE: Duration = Duration::from_secs(8);

/// Attend que l'interface du bandeau se déclare affichée.
#[derive(Default)]
pub struct Pret(Mutex<Option<oneshot::Sender<()>>>);

impl Pret {
    /// L'interface du bandeau est montée.
    pub fn signaler(&self) {
        if let Some(envoi) = self.0.lock().unwrap_or_else(PoisonError::into_inner).take() {
            // Personne n'attend plus : la session a déjà été refusée.
            let _ = envoi.send(());
        }
    }

    fn attendre(&self) -> oneshot::Receiver<()> {
        let (envoi, reponse) = oneshot::channel();
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(envoi);
        reponse
    }
}

/// Montre le bandeau en haut de l'écran principal. Faux s'il ne s'affiche pas : il est alors retiré.
pub async fn montrer(app: &AppHandle) -> bool {
    retirer(app);
    let Some(pret) = app.try_state::<Pret>() else {
        return false;
    };
    let reponse = pret.attendre();
    let cache_webview = app.state::<Etat>().cache_webview.clone();
    let fenetre = WebviewWindowBuilder::new(app, FENETRE, WebviewUrl::default())
        .title("Aria Portail : session en cours")
        .inner_size(LARGEUR, HAUTEUR)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .shadow(true)
        .always_on_top(true)
        .focused(false)
        .theme(Some(Theme::Dark))
        .background_color(Color(3, 8, 18, 255))
        // Contrat : les données de WebView2 restent dans le dossier de l'appli.
        .data_directory(cache_webview)
        .build();
    let Ok(fenetre) = fenetre else {
        return false;
    };
    if let Ok(Some(ecran)) = fenetre.primary_monitor() {
        let echelle = ecran.scale_factor();
        let largeur = f64::from(ecran.size().width) / echelle;
        let _ = fenetre.set_position(LogicalPosition::new((largeur - LARGEUR) / 2.0, 8.0));
    }
    let affiche = tokio::time::timeout(DELAI_AFFICHAGE, reponse).await;
    if matches!(affiche, Ok(Ok(()))) && fenetre.is_visible().unwrap_or(false) {
        return true;
    }
    retirer(app);
    false
}

/// Retire le bandeau, s'il est là.
pub fn retirer(app: &AppHandle) {
    if let Some(fenetre) = app.get_webview_window(FENETRE) {
        // `destroy` ne repasse pas par la demande de fermeture, qui couperait la session.
        let _ = fenetre.destroy();
    }
}
