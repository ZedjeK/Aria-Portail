//! Les commandes de l'appli que l'interface peut appeler, en plus de celles du socle. Chacune doit aussi figurer
//! dans build.rs et dans capabilities\principale.json, sinon l'interface ne peut pas l'appeler.
//!
//! Les erreurs remontent en texte français : l'interface les montre telles quelles. Jamais de secret dedans. Les
//! arguments viennent de l'interface : [`Portail`] les vérifie avant tout usage.

use aria_coeur::fenetre::Etat;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, State};

use crate::bandeau::Pret;
use crate::mesure::Releve;
use crate::pare_feu::{self, EtatRegle};
use crate::portail::{EtatVu, InvitationVue, Portail, Visiteur};
use crate::saisie::Entree;

#[tauri::command]
pub async fn etat_appairage(
    app: AppHandle,
    etat: State<'_, Etat>,
    portail: State<'_, Portail>,
) -> Result<EtatVu, String> {
    portail.etat(&app, &etat.dossier).await
}

#[tauri::command]
pub async fn creer_invitation(
    app: AppHandle,
    etat: State<'_, Etat>,
    portail: State<'_, Portail>,
) -> Result<InvitationVue, String> {
    portail.inviter(&app, &etat.dossier).await
}

#[tauri::command]
pub async fn ouvrir_reception(
    app: AppHandle,
    etat: State<'_, Etat>,
    portail: State<'_, Portail>,
) -> Result<(), String> {
    portail.recevoir(&app, &etat.dossier).await
}

#[tauri::command]
pub async fn arreter_reception(
    app: AppHandle,
    etat: State<'_, Etat>,
    portail: State<'_, Portail>,
) -> Result<(), String> {
    portail.arreter(&app, &etat.dossier).await
}

#[tauri::command]
pub async fn repondre_demande(
    app: AppHandle,
    etat: State<'_, Etat>,
    portail: State<'_, Portail>,
    numero: u32,
    accepte: bool,
    controle: bool,
) -> Result<(), String> {
    portail.repondre(&app, &etat.dossier, numero, accepte, controle)
}

#[tauri::command]
pub async fn rejoindre(
    app: AppHandle,
    etat: State<'_, Etat>,
    portail: State<'_, Portail>,
    invitation: String,
) -> Result<String, String> {
    portail.rejoindre(&app, &etat.dossier, &invitation).await
}

#[tauri::command]
pub async fn tester_liaison(
    app: AppHandle,
    etat: State<'_, Etat>,
    portail: State<'_, Portail>,
    cle: String,
) -> Result<String, String> {
    portail.tester(&app, &etat.dossier, &cle).await
}

#[tauri::command]
pub async fn oublier_appareil(
    app: AppHandle,
    etat: State<'_, Etat>,
    portail: State<'_, Portail>,
    cle: String,
) -> Result<(), String> {
    portail.oublier(&app, &etat.dossier, &cle)
}

#[tauri::command]
pub async fn ouvrir_session(
    app: AppHandle,
    etat: State<'_, Etat>,
    portail: State<'_, Portail>,
    cle: String,
) -> Result<String, String> {
    portail.ouvrir(&app, &etat.dossier, &cle).await
}

#[tauri::command]
pub async fn couper_session(
    app: AppHandle,
    etat: State<'_, Etat>,
    portail: State<'_, Portail>,
) -> Result<(), String> {
    portail.couper(&app, &etat.dossier)
}

/// Pour le bandeau : le PC connecté.
#[tauri::command]
pub fn visiteur(portail: State<'_, Portail>) -> Option<Visiteur> {
    portail.visiteur()
}

/// Le bandeau est affiché : la session peut commencer.
#[tauri::command]
pub fn bandeau_pret(pret: State<'_, Pret>) {
    pret.signaler();
}

/// La page d'écran est prête : les images de la session passent par ce canal.
#[tauri::command]
pub fn regarder(
    app: AppHandle,
    etat: State<'_, Etat>,
    portail: State<'_, Portail>,
    canal: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    portail.regarder(&app, &etat.dossier, canal)
}

#[tauri::command]
pub fn image_affichee(portail: State<'_, Portail>, sonde: Option<u32>) {
    portail.image_affichee(sonde);
}

/// Le délai et le débit de la session que tu regardes ; l'interface la relève chaque seconde tant qu'elle l'affiche.
#[tauri::command]
pub fn mesurer_session(portail: State<'_, Portail>) -> Option<Releve> {
    portail.mesurer()
}

/// Où en est la règle du pare-feu : lue sans droits administrateur.
#[tauri::command(async)]
pub fn etat_pare_feu() -> Result<EtatRegle, String> {
    pare_feu::etat()
}

/// Ouvre (`ouvrir`) ou retire la règle du pare-feu. Windows demande l'accord administrateur ; la commande attend la
/// réponse, d'où son fil à part.
#[tauri::command(async)]
pub fn regler_pare_feu(app: AppHandle, ouvrir: bool) -> Result<EtatRegle, String> {
    pare_feu::regler(&app, ouvrir)
}

/// Les gestes arrivent par petits paquets, une fois par image affichée au plus.
const GESTES_PAR_APPEL: usize = 64;

#[tauri::command]
pub fn saisir(portail: State<'_, Portail>, entrees: Vec<Entree>) -> Result<(), String> {
    if entrees.len() > GESTES_PAR_APPEL {
        return Err("trop de gestes d'un coup".to_owned());
    }
    portail.saisir(&entrees);
    Ok(())
}
