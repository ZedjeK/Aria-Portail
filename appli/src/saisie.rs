//! Souris et clavier à distance : ce qui voyage sur la liaison, et ce qui est joué sur le PC contrôlé. Le droit de
//! contrôler ne se décide pas ici : sans lui, rien de tout cela n'est lu (voir [`crate::video`]).
//!
//! Ni Ctrl + Alt + Suppr, ni raccourcis du système, ni fenêtres administrateur : Windows les réserve.

use std::collections::HashSet;

use serde::Deserialize;

/// Les touches sans caractère, sous leur nom dans le navigateur. Leur rang voyage sur la liaison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
pub enum Touche {
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Shift,
    Control,
    Alt,
    CapsLock,
}

impl Touche {
    const TOUTES: [Self; 30] = [
        Self::Enter,
        Self::Escape,
        Self::Tab,
        Self::Backspace,
        Self::Delete,
        Self::Insert,
        Self::Home,
        Self::End,
        Self::PageUp,
        Self::PageDown,
        Self::ArrowUp,
        Self::ArrowDown,
        Self::ArrowLeft,
        Self::ArrowRight,
        Self::F1,
        Self::F2,
        Self::F3,
        Self::F4,
        Self::F5,
        Self::F6,
        Self::F7,
        Self::F8,
        Self::F9,
        Self::F10,
        Self::F11,
        Self::F12,
        Self::Shift,
        Self::Control,
        Self::Alt,
        Self::CapsLock,
    ];

    fn rang(self) -> u8 {
        let rang = Self::TOUTES.iter().position(|t| *t == self).unwrap_or(0);
        u8::try_from(rang).unwrap_or(0)
    }
}

/// Les boutons de la souris : gauche, droit, milieu.
const BOUTONS: u8 = 3;

/// Un geste de la personne qui contrôle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(tag = "genre", rename_all = "lowercase")]
pub enum Entree {
    /// La position sur l'écran partagé, de 0 à 65535 : l'échelle d'affichage n'y change rien.
    Souris {
        x: u16,
        y: u16,
    },
    Bouton {
        bouton: u8,
        enfonce: bool,
    },
    Molette {
        dx: i16,
        dy: i16,
    },
    /// Un caractère tapé, quelle que soit la disposition des deux claviers.
    Texte {
        caractere: char,
    },
    Touche {
        touche: Touche,
        enfonce: bool,
    },
    /// Une lettre frappée avec Ctrl ou Alt : la touche qui la porte chez le PC contrôlé.
    Raccourci {
        caractere: char,
    },
    /// La fenêtre de l'autre a perdu la main : plus rien ne doit rester enfoncé.
    Relacher,
}

const SOURIS: u8 = 1;
const BOUTON: u8 = 2;
const MOLETTE: u8 = 3;
const TEXTE: u8 = 4;
const TOUCHE: u8 = 5;
const RACCOURCI: u8 = 6;
const RELACHER: u8 = 7;

/// La longueur du contenu qui suit un octet de genre, ou rien pour un genre inconnu.
pub fn longueur(genre: u8) -> Option<usize> {
    match genre {
        SOURIS | MOLETTE | TEXTE | RACCOURCI => Some(4),
        BOUTON | TOUCHE => Some(2),
        RELACHER => Some(0),
        _ => None,
    }
}

impl Entree {
    /// Le message à envoyer.
    pub fn octets(self) -> Vec<u8> {
        let deux = |genre: u8, a: [u8; 2], b: [u8; 2]| vec![genre, a[0], a[1], b[0], b[1]];
        let lettre = |genre: u8, c: char| {
            let mut v = vec![genre];
            v.extend_from_slice(&u32::from(c).to_be_bytes());
            v
        };
        match self {
            Self::Souris { x, y } => deux(SOURIS, x.to_be_bytes(), y.to_be_bytes()),
            Self::Bouton { bouton, enfonce } => vec![BOUTON, bouton, u8::from(enfonce)],
            Self::Molette { dx, dy } => deux(MOLETTE, dx.to_be_bytes(), dy.to_be_bytes()),
            Self::Texte { caractere } => lettre(TEXTE, caractere),
            Self::Touche { touche, enfonce } => vec![TOUCHE, touche.rang(), u8::from(enfonce)],
            Self::Raccourci { caractere } => lettre(RACCOURCI, caractere),
            Self::Relacher => vec![RELACHER],
        }
    }

    /// Relit un message venu du réseau : rien s'il n'est pas exactement attendu.
    pub fn lire(genre: u8, contenu: &[u8]) -> Option<Self> {
        let oui_non = |o: u8| match o {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        };
        let entree = match (genre, contenu) {
            (SOURIS, &[a, b, c, d]) => Self::Souris {
                x: u16::from_be_bytes([a, b]),
                y: u16::from_be_bytes([c, d]),
            },
            (BOUTON, &[bouton, e]) if bouton < BOUTONS => Self::Bouton {
                bouton,
                enfonce: oui_non(e)?,
            },
            (MOLETTE, &[a, b, c, d]) => Self::Molette {
                dx: i16::from_be_bytes([a, b]),
                dy: i16::from_be_bytes([c, d]),
            },
            (TEXTE | RACCOURCI, &[a, b, c, d]) => {
                let caractere =
                    char::from_u32(u32::from_be_bytes([a, b, c, d])).filter(|c| !c.is_control())?;
                if genre == TEXTE {
                    Self::Texte { caractere }
                } else {
                    Self::Raccourci { caractere }
                }
            }
            (TOUCHE, &[rang, e]) => Self::Touche {
                touche: *Touche::TOUTES.get(usize::from(rang))?,
                enfonce: oui_non(e)?,
            },
            (RELACHER, []) => Self::Relacher,
            _ => return None,
        };
        Some(entree)
    }
}

/// Ce qui joue vraiment les gestes : Windows, ou une imitation dans les tests.
pub trait Pilote {
    fn souris(&mut self, x: u16, y: u16);
    fn bouton(&mut self, bouton: u8, enfonce: bool);
    fn molette(&mut self, dx: i16, dy: i16);
    fn texte(&mut self, caractere: char);
    fn touche(&mut self, touche: Touche, enfonce: bool);
    fn raccourci(&mut self, caractere: char);
}

/// Les mains à distance : elles retiennent ce qui est enfoncé et le relâchent quand la session finit.
pub struct Mains<P: Pilote> {
    pilote: P,
    boutons: HashSet<u8>,
    touches: HashSet<Touche>,
}

impl<P: Pilote> Mains<P> {
    pub fn new(pilote: P) -> Self {
        Self {
            pilote,
            boutons: HashSet::new(),
            touches: HashSet::new(),
        }
    }

    pub fn jouer(&mut self, entree: Entree) {
        match entree {
            Entree::Souris { x, y } => self.pilote.souris(x, y),
            Entree::Bouton { bouton, enfonce } => {
                // On ne relâche que ce qu'on a enfoncé.
                let a_jouer = if enfonce {
                    self.boutons.insert(bouton);
                    true
                } else {
                    self.boutons.remove(&bouton)
                };
                if a_jouer {
                    self.pilote.bouton(bouton, enfonce);
                }
            }
            Entree::Molette { dx, dy } => self.pilote.molette(dx, dy),
            Entree::Texte { caractere } => self.pilote.texte(caractere),
            Entree::Touche { touche, enfonce } => {
                let a_jouer = if enfonce {
                    self.touches.insert(touche);
                    true
                } else {
                    self.touches.remove(&touche)
                };
                if a_jouer {
                    self.pilote.touche(touche, enfonce);
                }
            }
            Entree::Raccourci { caractere } => self.pilote.raccourci(caractere),
            Entree::Relacher => self.relacher(),
        }
    }

    pub fn relacher(&mut self) {
        for bouton in std::mem::take(&mut self.boutons) {
            self.pilote.bouton(bouton, false);
        }
        for touche in std::mem::take(&mut self.touches) {
            self.pilote.touche(touche, false);
        }
    }
}

impl<P: Pilote> Drop for Mains<P> {
    fn drop(&mut self) {
        self.relacher();
    }
}

pub use windows_::{PiloteWindows, fenetre_active_reservee};

mod windows_ {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use windows::Win32::System::Threading::{
        OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    use super::{Pilote, Touche};

    #[allow(unsafe_code)]
    fn envoyer(entrees: &[INPUT]) {
        let taille = i32::try_from(size_of::<INPUT>()).unwrap_or_default();
        // SAFETY : des structures INPUT entièrement remplies, et leur taille exacte.
        // Windows ignore sans le dire ce qu'une fenêtre protégée refuse : voir `fenetre_active_reservee`.
        let _ = unsafe { SendInput(entrees, taille) };
    }

    fn souris_(dx: i32, dy: i32, donnee: i32, options: MOUSE_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    // La molette porte un nombre signé dans un champ non signé.
                    mouseData: donnee as u32,
                    dwFlags: options,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn clavier(vk: u16, scan: u16, options: KEYBD_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: scan,
                    dwFlags: options,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    /// Le code Windows d'une touche, et si elle fait partie du pavé « étendu ».
    fn code(touche: Touche) -> (VIRTUAL_KEY, bool) {
        match touche {
            Touche::Enter => (VK_RETURN, false),
            Touche::Escape => (VK_ESCAPE, false),
            Touche::Tab => (VK_TAB, false),
            Touche::Backspace => (VK_BACK, false),
            Touche::Delete => (VK_DELETE, true),
            Touche::Insert => (VK_INSERT, true),
            Touche::Home => (VK_HOME, true),
            Touche::End => (VK_END, true),
            Touche::PageUp => (VK_PRIOR, true),
            Touche::PageDown => (VK_NEXT, true),
            Touche::ArrowUp => (VK_UP, true),
            Touche::ArrowDown => (VK_DOWN, true),
            Touche::ArrowLeft => (VK_LEFT, true),
            Touche::ArrowRight => (VK_RIGHT, true),
            Touche::F1 => (VK_F1, false),
            Touche::F2 => (VK_F2, false),
            Touche::F3 => (VK_F3, false),
            Touche::F4 => (VK_F4, false),
            Touche::F5 => (VK_F5, false),
            Touche::F6 => (VK_F6, false),
            Touche::F7 => (VK_F7, false),
            Touche::F8 => (VK_F8, false),
            Touche::F9 => (VK_F9, false),
            Touche::F10 => (VK_F10, false),
            Touche::F11 => (VK_F11, false),
            Touche::F12 => (VK_F12, false),
            Touche::Shift => (VK_SHIFT, false),
            Touche::Control => (VK_CONTROL, false),
            Touche::Alt => (VK_MENU, false),
            Touche::CapsLock => (VK_CAPITAL, false),
        }
    }

    /// Joue les gestes avec `SendInput`, sur la session Windows de la personne.
    pub struct PiloteWindows;

    impl Pilote for PiloteWindows {
        fn souris(&mut self, x: u16, y: u16) {
            // Coordonnées absolues sur l'écran principal, celui qui est partagé.
            let options = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE;
            envoyer(&[souris_(i32::from(x), i32::from(y), 0, options)]);
        }

        fn bouton(&mut self, bouton: u8, enfonce: bool) {
            let options = match (bouton, enfonce) {
                (0, true) => MOUSEEVENTF_LEFTDOWN,
                (0, false) => MOUSEEVENTF_LEFTUP,
                (1, true) => MOUSEEVENTF_RIGHTDOWN,
                (1, false) => MOUSEEVENTF_RIGHTUP,
                (_, true) => MOUSEEVENTF_MIDDLEDOWN,
                (_, false) => MOUSEEVENTF_MIDDLEUP,
            };
            envoyer(&[souris_(0, 0, 0, options)]);
        }

        fn molette(&mut self, dx: i16, dy: i16) {
            if dy != 0 {
                envoyer(&[souris_(0, 0, i32::from(dy), MOUSEEVENTF_WHEEL)]);
            }
            if dx != 0 {
                envoyer(&[souris_(0, 0, i32::from(dx), MOUSEEVENTF_HWHEEL)]);
            }
        }

        fn texte(&mut self, caractere: char) {
            let mut unites = [0u16; 2];
            for unite in caractere.encode_utf16(&mut unites) {
                envoyer(&[
                    clavier(0, *unite, KEYEVENTF_UNICODE),
                    clavier(0, *unite, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
                ]);
            }
        }

        fn touche(&mut self, touche: Touche, enfonce: bool) {
            let (vk, etendue) = code(touche);
            let mut options = KEYBD_EVENT_FLAGS(0);
            if etendue {
                options |= KEYEVENTF_EXTENDEDKEY;
            }
            if !enfonce {
                options |= KEYEVENTF_KEYUP;
            }
            envoyer(&[clavier(vk.0, 0, options)]);
        }

        #[allow(unsafe_code)]
        fn raccourci(&mut self, caractere: char) {
            let Ok(unite) = u16::try_from(u32::from(caractere)) else {
                return;
            };
            // SAFETY : lecture de la disposition du clavier pour un caractère.
            let cherche = unsafe { VkKeyScanW(unite) };
            // -1 : aucune touche de ce clavier ne porte ce caractère.
            if cherche == -1 {
                self.texte(caractere);
                return;
            }
            let vk = (cherche as u16) & 0xff;
            envoyer(&[
                clavier(vk, 0, KEYBD_EVENT_FLAGS(0)),
                clavier(vk, 0, KEYEVENTF_KEYUP),
            ]);
        }
    }

    /// La fenêtre active appartient-elle à un programme lancé en administrateur ? Windows y ignore alors les gestes
    /// d'un programme ordinaire, sans le dire.
    #[allow(unsafe_code)]
    pub fn fenetre_active_reservee() -> bool {
        let mut processus = 0;
        // SAFETY : un pointeur vers une variable locale ; une fenêtre disparue donne un identifiant nul.
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut processus)) };
        if processus == 0 {
            return false;
        }
        // SAFETY : la poignée est fermée plus bas.
        let Ok(poignee) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, processus) })
        else {
            return true;
        };
        let mut jeton = HANDLE::default();
        // SAFETY : la poignée du processus est valide ; le jeton est fermé plus bas.
        let ouvert = unsafe { OpenProcessToken(poignee, TOKEN_QUERY, &mut jeton) };
        let reservee = if ouvert.is_ok() {
            let mut elevation = TOKEN_ELEVATION::default();
            let mut longueur = 0;
            let taille = u32::try_from(size_of::<TOKEN_ELEVATION>()).unwrap_or_default();
            // SAFETY : un tampon de la taille annoncée.
            let lu = unsafe {
                GetTokenInformation(
                    jeton,
                    TokenElevation,
                    Some((&raw mut elevation).cast()),
                    taille,
                    &mut longueur,
                )
            };
            // SAFETY : jeton ouvert ci-dessus, fermé une fois.
            let _ = unsafe { CloseHandle(jeton) };
            lu.is_ok() && elevation.TokenIsElevated != 0
        } else {
            // Un programme ordinaire n'a pas le droit d'ouvrir le jeton d'un programme élevé.
            true
        };
        // SAFETY : poignée ouverte ci-dessus, fermée une fois.
        let _ = unsafe { CloseHandle(poignee) };
        reservee
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    #[derive(Clone, Default)]
    struct Imitation(Arc<Mutex<Vec<String>>>);

    impl Imitation {
        fn noter(&self, geste: String) {
            self.0.lock().unwrap().push(geste);
        }
        fn gestes(&self) -> Vec<String> {
            self.0.lock().unwrap().clone()
        }
    }

    impl Pilote for Imitation {
        fn souris(&mut self, x: u16, y: u16) {
            self.noter(format!("souris {x} {y}"));
        }
        fn bouton(&mut self, bouton: u8, enfonce: bool) {
            self.noter(format!("bouton {bouton} {enfonce}"));
        }
        fn molette(&mut self, dx: i16, dy: i16) {
            self.noter(format!("molette {dx} {dy}"));
        }
        fn texte(&mut self, caractere: char) {
            self.noter(format!("texte {caractere}"));
        }
        fn touche(&mut self, touche: Touche, enfonce: bool) {
            self.noter(format!("touche {touche:?} {enfonce}"));
        }
        fn raccourci(&mut self, caractere: char) {
            self.noter(format!("raccourci {caractere}"));
        }
    }

    fn aller_retour(entree: Entree) -> Option<Entree> {
        let octets = entree.octets();
        let (genre, contenu) = octets.split_first()?;
        assert_eq!(longueur(*genre), Some(contenu.len()));
        Entree::lire(*genre, contenu)
    }

    #[test]
    fn chaque_geste_se_relit_tel_quel() {
        for entree in [
            Entree::Souris { x: 0, y: 65535 },
            Entree::Bouton {
                bouton: 2,
                enfonce: true,
            },
            Entree::Molette { dx: -120, dy: 240 },
            Entree::Texte { caractere: '€' },
            Entree::Texte { caractere: '🙂' },
            Entree::Touche {
                touche: Touche::CapsLock,
                enfonce: false,
            },
            Entree::Raccourci { caractere: 'c' },
            Entree::Relacher,
        ] {
            assert_eq!(aller_retour(entree), Some(entree));
        }
    }

    #[test]
    fn un_message_hostile_est_refuse() {
        assert_eq!(Entree::lire(BOUTON, &[9, 1]), None);
        assert_eq!(Entree::lire(BOUTON, &[0, 2]), None);
        assert_eq!(Entree::lire(TOUCHE, &[200, 1]), None);
        assert_eq!(Entree::lire(TEXTE, &[0, 0, 0, 7]), None);
        assert_eq!(Entree::lire(TEXTE, &[0, 0x11, 0, 0]), None);
        assert_eq!(Entree::lire(SOURIS, &[1]), None);
        assert_eq!(longueur(99), None);
    }

    #[test]
    fn a_la_fin_de_la_session_rien_ne_reste_enfonce() {
        let imitation = Imitation::default();
        {
            let mut mains = Mains::new(imitation.clone());
            mains.jouer(Entree::Bouton {
                bouton: 0,
                enfonce: true,
            });
            mains.jouer(Entree::Touche {
                touche: Touche::Shift,
                enfonce: true,
            });
        }
        assert_eq!(
            imitation.gestes(),
            [
                "bouton 0 true",
                "touche Shift true",
                "bouton 0 false",
                "touche Shift false"
            ]
        );
    }

    #[test]
    fn on_ne_relache_que_ce_qu_on_a_enfonce() {
        let imitation = Imitation::default();
        let mut mains = Mains::new(imitation.clone());
        mains.jouer(Entree::Bouton {
            bouton: 1,
            enfonce: false,
        });
        mains.jouer(Entree::Touche {
            touche: Touche::Control,
            enfonce: false,
        });
        mains.jouer(Entree::Relacher);
        assert!(imitation.gestes().is_empty());
    }

    #[test]
    fn la_perte_de_la_fenetre_relache_tout_une_seule_fois() {
        let imitation = Imitation::default();
        let mut mains = Mains::new(imitation.clone());
        mains.jouer(Entree::Touche {
            touche: Touche::Alt,
            enfonce: true,
        });
        mains.jouer(Entree::Relacher);
        mains.jouer(Entree::Relacher);
        assert_eq!(imitation.gestes(), ["touche Alt true", "touche Alt false"]);
    }
}
