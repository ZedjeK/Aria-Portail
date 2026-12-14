//! La règle du pare-feu de Windows qui laisse un autre PC joindre celui-ci : le port d'écoute de la liaison, en UDP,
//! pour ce seul programme, sur les réseaux privés seulement. Rien d'autre : ni réseau public ou de domaine, ni autre
//! port, ni autre programme, et rien n'est ouvert sur la box.
//!
//! Poser ou retirer une règle exige les droits administrateur : c'est la seule opération élevée de l'appli
//! (`regler-pare-feu`, annoncée dans la fiche). Le socle la lance seule, dans une copie élevée de l'exe, après
//! l'accord de Windows (UAC). Lire l'état de la règle n'en demande aucun.
//!
//! La règle passe par l'API du pare-feu (COM), jamais par une commande : aucune ligne de commande à composer.
//!
//! « Désinstaller » (socle) ne retire pas la règle : le socle n'offre aucun point d'accroche pour une étape propre à
//! l'appli (ZedjeK/Aria-Modele#224). En attendant, le bouton « Retirer l'autorisation » fait ce retrait, et le README
//! demande de s'en servir avant de désinstaller. À retirer quand le socle l'offre.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use serde_json::{Value, json};
use tauri::AppHandle;

use crate::portail::PORT;

/// Le nom de l'opération déclarée au socle.
pub const OPERATION: &str = "regler-pare-feu";

/// Le nom de la règle : il la retrouve à l'ouverture, au retrait et à la lecture.
pub const NOM_REGLE: &str = "Aria-Portail : liaison entre PC";

const DESCRIPTION: &str =
    "Laisse un PC appairé joindre celui-ci : UDP, ce programme, réseaux privés seulement.";

/// Ce que l'opération élevée sait faire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Ouvrir,
    Retirer,
}

impl Action {
    /// Lit la demande reçue par la copie élevée : une entrée non fiable, dont seul un des deux mots est admis. Ni le
    /// port, ni le programme, ni le réseau ne viennent de la demande.
    ///
    /// # Errors
    /// Une action absente ou inconnue.
    pub fn lire(demande: &Value) -> Result<Self, String> {
        match demande.get("action").and_then(Value::as_str) {
            Some("ouvrir") => Ok(Self::Ouvrir),
            Some("retirer") => Ok(Self::Retirer),
            _ => Err("action inconnue".to_owned()),
        }
    }

    /// La demande à écrire pour la copie élevée.
    pub fn demande(self) -> Value {
        let mot = match self {
            Self::Ouvrir => "ouvrir",
            Self::Retirer => "retirer",
        };
        json!({ "action": mot })
    }
}

/// Où en est la règle, pour l'interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EtatRegle {
    /// La règle est là, telle que l'appli la pose.
    Ouverte,
    /// Aucune règle de ce nom.
    Absente,
    /// Une règle de ce nom existe mais autrement (autre exe, autre port, autre réseau) : à refaire.
    Differente,
}

/// Les réglages d'une règle qui comptent pour la sécurité, tels que Windows les donne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Regle {
    pub application: String,
    pub ports: String,
    pub protocole: i32,
    pub profils: i32,
    pub entrante: bool,
    pub autorisee: bool,
    pub active: bool,
}

/// Le protocole UDP, pour le pare-feu.
const UDP: i32 = 17;
/// Le profil « réseau privé », seul retenu.
const PROFIL_PRIVE: i32 = 2;

/// La règle voulue pour cet exe.
pub fn attendue(exe: &str) -> Regle {
    Regle {
        application: exe.to_owned(),
        ports: PORT.to_string(),
        protocole: UDP,
        profils: PROFIL_PRIVE,
        entrante: true,
        autorisee: true,
        active: true,
    }
}

/// Compare ce que Windows a trouvé à la règle voulue. Un chemin se compare sans tenir compte des majuscules.
pub fn comparer(trouvee: Option<&Regle>, exe: &str) -> EtatRegle {
    let Some(trouvee) = trouvee else {
        return EtatRegle::Absente;
    };
    let voulue = attendue(exe);
    let pareil = trouvee.application.to_lowercase() == voulue.application.to_lowercase()
        && Regle {
            application: String::new(),
            ..trouvee.clone()
        } == Regle {
            application: String::new(),
            ..voulue
        };
    if pareil {
        EtatRegle::Ouverte
    } else {
        EtatRegle::Differente
    }
}

fn exe_courant() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| format!("exe introuvable : {e}"))?;
    exe.to_str()
        .map(str::to_owned)
        .ok_or_else(|| "le chemin de l'exe n'est pas lisible".to_owned())
}

/// L'opération élevée `regler-pare-feu`, exécutée seule par la copie élevée de l'exe.
///
/// # Errors
/// Une demande inconnue, ou un refus du pare-feu de Windows.
pub fn operation(demande: &Value) -> Result<Value, String> {
    match Action::lire(demande)? {
        Action::Ouvrir => {
            let _com = windows_::Com::init();
            // Une règle déjà là (même nom) est remplacée, jamais doublée.
            windows_::retirer(NOM_REGLE)?;
            windows_::ecrire(NOM_REGLE, DESCRIPTION, &attendue(&exe_courant()?))?;
            Ok(json!({ "regle": NOM_REGLE }))
        }
        Action::Retirer => {
            let _com = windows_::Com::init();
            let retirees = windows_::retirer(NOM_REGLE)?;
            Ok(json!({ "retirees": retirees }))
        }
    }
}

/// Où en est la règle. Se lit sans droits administrateur.
///
/// # Errors
/// Le pare-feu de Windows ne répond pas.
pub fn etat() -> Result<EtatRegle, String> {
    let exe = exe_courant()?;
    let _com = windows_::Com::init();
    Ok(comparer(windows_::lire(NOM_REGLE)?.as_ref(), &exe))
}

/// Une seule demande à la fois : deux fenêtres de Windows ouvertes ensemble ne se démêleraient pas.
static EN_COURS: AtomicBool = AtomicBool::new(false);

struct Verrou;

impl Verrou {
    fn prendre() -> Result<Self, String> {
        if EN_COURS.swap(true, Ordering::SeqCst) {
            return Err(
                "Une demande au pare-feu est déjà en cours : réponds d'abord à la fenêtre de Windows."
                    .to_owned(),
            );
        }
        Ok(Self)
    }
}

impl Drop for Verrou {
    fn drop(&mut self) {
        EN_COURS.store(false, Ordering::SeqCst);
    }
}

/// Ouvre ou retire la règle, après l'accord de Windows (UAC), puis relit son état : rien n'est annoncé qui ne se
/// relise pas.
///
/// # Errors
/// Un refus dans la fenêtre de Windows, un échec du pare-feu, ou une règle qui ne se relit pas comme voulu. Le
/// message se montre tel quel.
pub fn regler(app: &AppHandle, ouvrir: bool) -> Result<EtatRegle, String> {
    let _verrou = Verrou::prendre()?;
    let action = if ouvrir { Action::Ouvrir } else { Action::Retirer };
    aria_coeur::fenetre::droits::executer_eleve(app, OPERATION, &action.demande())
        .map_err(|e| format!("Le pare-feu n'a pas été modifié : {e}."))?;
    let relu = etat()?;
    let attendu = if ouvrir {
        EtatRegle::Ouverte
    } else {
        EtatRegle::Absente
    };
    if relu != attendu {
        return Err("Le pare-feu a répondu, mais la règle ne se relit pas comme voulu.".to_owned());
    }
    Ok(relu)
}

mod windows_ {
    use windows::Win32::Foundation::VARIANT_BOOL;
    use windows::Win32::NetworkManagement::WindowsFirewall::{
        INetFwPolicy2, INetFwRule, INetFwRules, NET_FW_ACTION_ALLOW, NET_FW_RULE_DIR_IN, NetFwPolicy2,
        NetFwRule,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    use windows::core::BSTR;

    use super::Regle;

    /// « Fichier introuvable » : ce que Windows répond pour une règle qui n'existe pas.
    const INTROUVABLE: i32 = 0x8007_0002_u32 as i32;

    /// COM ouvert pour le fil en cours, refermé à la fin.
    pub struct Com(bool);

    impl Com {
        #[allow(unsafe_code)]
        pub fn init() -> Self {
            // SAFETY : ouverture de COM pour ce fil ; refermée par `Drop` seulement si elle a réussi. Un fil déjà
            // ouvert autrement (la fenêtre) refuse sans dommage : COM y est déjà prêt.
            Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
        }
    }

    impl Drop for Com {
        #[allow(unsafe_code)]
        fn drop(&mut self) {
            if self.0 {
                // SAFETY : appariée à l'ouverture réussie de `init`.
                unsafe { CoUninitialize() };
            }
        }
    }

    #[allow(unsafe_code)]
    fn regles() -> Result<INetFwRules, String> {
        let erreur = |e: windows::core::Error| format!("pare-feu de Windows injoignable : {e}");
        // SAFETY : création d'un objet COM de Windows ; l'appelant le possède et le libère en le laissant tomber.
        let politique: INetFwPolicy2 =
            unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER) }.map_err(erreur)?;
        // SAFETY : appel de méthode sur l'objet COM valide ci-dessus.
        unsafe { politique.Rules() }.map_err(erreur)
    }

    fn bool_com(valeur: bool) -> VARIANT_BOOL {
        VARIANT_BOOL::from(valeur)
    }

    /// La règle de ce nom, ou rien si elle n'existe pas.
    #[allow(unsafe_code)]
    pub fn lire(nom: &str) -> Result<Option<Regle>, String> {
        let regles = regles()?;
        // SAFETY : appel de méthode sur un objet COM valide.
        let regle: INetFwRule = match unsafe { regles.Item(&BSTR::from(nom)) } {
            Ok(regle) => regle,
            Err(e) if e.code().0 == INTROUVABLE => return Ok(None),
            Err(e) => return Err(format!("règle illisible : {e}")),
        };
        let illisible = |e: windows::core::Error| format!("règle illisible : {e}");
        // SAFETY : lectures simples sur un objet COM valide.
        unsafe {
            Ok(Some(Regle {
                application: regle.ApplicationName().map_err(illisible)?.to_string(),
                ports: regle.LocalPorts().map_err(illisible)?.to_string(),
                protocole: regle.Protocol().map_err(illisible)?,
                profils: regle.Profiles().map_err(illisible)?,
                entrante: regle.Direction().map_err(illisible)? == NET_FW_RULE_DIR_IN,
                autorisee: regle.Action().map_err(illisible)? == NET_FW_ACTION_ALLOW,
                active: regle.Enabled().map_err(illisible)?.as_bool(),
            }))
        }
    }

    /// Pose la règle. Elle ne vaut que pour ce que `regle` décrit.
    #[allow(unsafe_code)]
    pub fn ecrire(nom: &str, description: &str, regle: &Regle) -> Result<(), String> {
        let regles = regles()?;
        let refus = |e: windows::core::Error| format!("règle refusée par Windows : {e}");
        // SAFETY : création d'un objet COM de Windows.
        let nouvelle: INetFwRule =
            unsafe { CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER) }.map_err(refus)?;
        // SAFETY : réglages d'un objet COM valide, puis son ajout à la liste des règles.
        unsafe {
            nouvelle.SetName(&BSTR::from(nom)).map_err(refus)?;
            nouvelle.SetDescription(&BSTR::from(description)).map_err(refus)?;
            nouvelle
                .SetApplicationName(&BSTR::from(regle.application.as_str()))
                .map_err(refus)?;
            nouvelle.SetProtocol(regle.protocole).map_err(refus)?;
            nouvelle
                .SetLocalPorts(&BSTR::from(regle.ports.as_str()))
                .map_err(refus)?;
            nouvelle.SetDirection(NET_FW_RULE_DIR_IN).map_err(refus)?;
            nouvelle.SetAction(NET_FW_ACTION_ALLOW).map_err(refus)?;
            nouvelle.SetProfiles(regle.profils).map_err(refus)?;
            nouvelle.SetEnabled(bool_com(regle.active)).map_err(refus)?;
            regles.Add(&nouvelle).map_err(refus)
        }
    }

    /// Retire toutes les règles de ce nom ; dit combien.
    #[allow(unsafe_code)]
    pub fn retirer(nom: &str) -> Result<usize, String> {
        let regles = regles()?;
        // Un plafond : une règle qui ne part pas ne fait pas tourner la boucle sans fin. À chaque tour, `retirees`
        // règles de ce nom sont déjà parties.
        for retirees in 0..16 {
            // SAFETY : appel de méthode sur un objet COM valide.
            match unsafe { regles.Item(&BSTR::from(nom)) } {
                Err(e) if e.code().0 == INTROUVABLE => return Ok(retirees),
                Err(e) => return Err(format!("règle illisible : {e}")),
                Ok(_) => {}
            }
            // SAFETY : appel de méthode sur un objet COM valide.
            unsafe { regles.Remove(&BSTR::from(nom)) }.map_err(|e| format!("règle pas retirée : {e}"))?;
        }
        Err("la règle ne part pas : trop d'exemplaires".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Users\Jean Dupont\.Aria-Portail\programme\Aria-Portail.exe";

    #[test]
    fn la_demande_n_admet_que_deux_actions() {
        for action in [Action::Ouvrir, Action::Retirer] {
            assert_eq!(Action::lire(&action.demande()), Ok(action));
        }
        for mauvaise in [
            json!({}),
            json!({ "action": "tout-ouvrir" }),
            json!({ "action": "OUVRIR" }),
            json!({ "action": 1 }),
            json!(["ouvrir"]),
            json!("ouvrir"),
        ] {
            assert!(Action::lire(&mauvaise).is_err(), "{mauvaise}");
        }
    }

    #[test]
    fn le_port_et_le_programme_ne_viennent_pas_de_la_demande() {
        // Même si la demande en porte, la règle se compose d'ailleurs.
        let hostile = json!({ "action": "ouvrir", "port": 22, "programme": r"C:\evil.exe", "profils": 7 });
        assert_eq!(Action::lire(&hostile), Ok(Action::Ouvrir));
        let regle = attendue(EXE);
        assert_eq!(regle.ports, "47900");
        assert_eq!(regle.application, EXE);
    }

    #[test]
    fn la_regle_ne_vaut_que_pour_udp_entrant_sur_le_reseau_prive() {
        let regle = attendue(EXE);
        assert_eq!(regle.protocole, 17, "UDP");
        assert_eq!(
            regle.profils, 2,
            "réseau privé seulement, ni domaine (1) ni public (4)"
        );
        assert!(regle.entrante && regle.autorisee && regle.active);
    }

    #[test]
    fn la_regle_se_reconnait_ou_se_dit_differente() {
        assert_eq!(comparer(None, EXE), EtatRegle::Absente);
        assert_eq!(comparer(Some(&attendue(EXE)), EXE), EtatRegle::Ouverte);
        // Windows rend le chemin comme on l'a écrit, mais un autre PC l'écrit parfois en majuscules.
        assert_eq!(
            comparer(Some(&attendue(&EXE.to_uppercase())), EXE),
            EtatRegle::Ouverte
        );

        let autre_exe = attendue(r"C:\Temp\Aria-Portail.exe");
        let mut autre_port = attendue(EXE);
        autre_port.ports = "22".to_owned();
        let mut tous_reseaux = attendue(EXE);
        tous_reseaux.profils = 0x7fff_ffff;
        let mut desactivee = attendue(EXE);
        desactivee.active = false;
        let mut sortante = attendue(EXE);
        sortante.entrante = false;
        let mut tcp = attendue(EXE);
        tcp.protocole = 6;
        let mut bloquante = attendue(EXE);
        bloquante.autorisee = false;
        for differente in [
            autre_exe,
            autre_port,
            tous_reseaux,
            desactivee,
            sortante,
            tcp,
            bloquante,
        ] {
            assert_eq!(
                comparer(Some(&differente), EXE),
                EtatRegle::Differente,
                "{differente:?}"
            );
        }
    }

    #[test]
    fn l_etat_part_en_minuscules_vers_l_interface() {
        assert_eq!(
            serde_json::to_string(&EtatRegle::Ouverte).unwrap_or_default(),
            "\"ouverte\""
        );
        assert_eq!(
            serde_json::to_string(&EtatRegle::Differente).unwrap_or_default(),
            "\"differente\""
        );
    }

    #[test]
    fn une_seule_demande_a_la_fois() {
        let premiere = Verrou::prendre();
        assert!(premiere.is_ok());
        assert!(Verrou::prendre().is_err());
        drop(premiere);
        assert!(Verrou::prendre().is_ok());
    }

    /// Lit le vrai pare-feu de ce PC, sans rien y écrire : une règle qui n'existe pas se lit comme absente.
    /// `cargo test -- --ignored`
    #[test]
    #[ignore = "lit le pare-feu de Windows"]
    fn une_regle_inconnue_se_lit_comme_absente() {
        let _com = windows_::Com::init();
        assert_eq!(windows_::lire("Aria-Portail : essai inexistant 7f3a"), Ok(None));
    }
}
