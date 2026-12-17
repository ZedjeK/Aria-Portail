//! Aria Portail : l'exe Windows. Le socle (crate aria-coeur, fonction `fenetre`) prépare le dossier de données,
//! propose l'installation, ouvre la fenêtre Tauri et tient tout le contrat ; l'appli lui donne son identité et ses
//! propres commandes, listées dans build.rs.

// Pas de console derrière la fenêtre, sauf en débogage.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod appairage;
mod bandeau;
mod capture;
mod commandes;
mod liaison;
mod mesure;
mod pare_feu;
mod portail;
mod saisie;
mod video;
mod vue;

use aria_coeur::fenetre::droits::Operation;
use aria_coeur::fenetre::icone::EntreeMenu;
use aria_coeur::fenetre::{self, Appli};
use aria_coeur::identite::Identite;
use tauri::{Manager, Window, WindowEvent};

/// La promesse de l'appli, en une phrase.
// Laissée sur une ligne quelle que soit sa longueur : init.ps1 y écrit une promesse de 200 caractères au plus, et
// rustfmt couperait la ligne au-delà de la largeur fixée par rustfmt.toml (issue #57).
#[rustfmt::skip]
const PROMESSE: &str = "Prends la main sur tes PC et ceux de tes proches, sans compte ni abonnement.";

/// Ce que l'appli dit d'elle-même, rempli par init.ps1.
const IDENTITE: Identite = Identite {
    nom: "Portail",
    promesse: PROMESSE,
    // La version de `[workspace.package]` dans Cargo.toml : celle de l'appli, pas celle du socle.
    version: env!("CARGO_PKG_VERSION"),
    en_fond: false,
};

/// Les lignes de l'appli dans le menu de l'icône de notification (appli en arrière-plan). À adapter : « Agir sans
/// ouvrir » (`EntreeMenu::agir`, fait par `Appli::sur_menu`) et « Aller à » (`EntreeMenu::aller_a`, une page de
/// l'interface). Voir socle/LISEZ-MOI.md du modèle, « Icône de notification : état et menu ».
const MENU_ICONE: &[EntreeMenu] = &[EntreeMenu::aller_a("accueil", "Accueil")];

// L'état de l'icône de notification, lui, vient de l'appli : à chaque changement de son métier (un service démarre,
// s'arrête, demande attention), elle appelle `fenetre::icone::changer`. Sans cet appel, l'icône reste délavée sur
// « Rien d'actif », même quand l'appli travaille.

/// Les opérations qui exigent les droits administrateur : une seule, la règle du pare-feu (docs/FICHE.md).
const OPERATIONS_ELEVEES: &[(&str, Operation)] = &[(pare_feu::OPERATION, pare_feu::operation)];

/// Pas de session sans rien pour la montrer : fermer le bandeau ou la fenêtre de l'appli la coupe, et un bandeau
/// réduit (« Afficher le Bureau ») revient aussitôt.
fn surveiller_session(fenetre: &Window, evenement: &WindowEvent) {
    match (fenetre.label(), evenement) {
        (bandeau::FENETRE, WindowEvent::CloseRequested { .. }) | ("principale", WindowEvent::Destroyed) => {
            if let Some(portail) = fenetre.try_state::<portail::Portail>() {
                portail.couper_si_ouverte();
            }
        }
        (bandeau::FENETRE, WindowEvent::Resized(_)) if fenetre.is_minimized().unwrap_or(false) => {
            let _ = fenetre.unminimize();
        }
        _ => {}
    }
}

fn main() {
    fenetre::lancer(
        IDENTITE,
        Appli::new(
            tauri::generate_context!(),
            tauri::generate_handler![
                commandes::etat_appairage,
                commandes::creer_invitation,
                commandes::ouvrir_reception,
                commandes::arreter_reception,
                commandes::saisir,
                commandes::regarder,
                commandes::image_affichee,
                commandes::mesurer_session,
                commandes::ouvrir_session,
                commandes::couper_session,
                commandes::visiteur,
                commandes::bandeau_pret,
                commandes::repondre_demande,
                commandes::rejoindre,
                commandes::tester_liaison,
                commandes::oublier_appareil,
                commandes::etat_pare_feu,
                commandes::regler_pare_feu,
            ],
        )
        .operations_elevees(OPERATIONS_ELEVEES)
        .preparer(|constructeur| {
            constructeur
                .manage(portail::Portail::default())
                .manage(bandeau::Pret::default())
                .on_window_event(surveiller_session)
        })
        .menu_icone(MENU_ICONE),
    );
}
