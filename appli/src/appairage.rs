//! Les règles de l'appairage, sans réseau : l'invitation à usage unique, le guichet qui la vérifie, la liste des
//! appareils appairés. Ce module n'ouvre aucune connexion et ne montre rien à l'écran.

use std::fs;
use std::io::{self, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use iroh::EndpointId;
use serde::{Deserialize, Serialize};

/// La durée de vie d'une invitation.
pub const VALIDITE: Duration = Duration::from_secs(10 * 60);
/// Après tant de secrets faux, l'invitation en cours est retirée.
const ESSAIS_MAX: u32 = 5;
/// Le début de toute invitation : il porte la version de son format.
const PREFIXE: &str = "portail1-";
/// Les adresses qu'une invitation peut porter.
pub const ADRESSES_MAX: usize = 8;
/// La longueur d'un nom d'appareil affiché.
const NOM_MAX: usize = 64;
/// Un texte collé plus long n'est pas lu.
const COLLE_MAX: usize = 4096;
/// La liste des appareils tient très au-dessous ; un fichier plus gros est tenu pour abîmé.
const LISTE_MAX: u64 = 1024 * 1024;

/// Ce qui ne va pas avec une invitation ou la liste des appareils.
#[derive(Debug, thiserror::Error)]
pub enum Erreur {
    #[error("ce texte n'est pas une invitation Aria Portail : copie-la en entier depuis l'autre PC")]
    Invitation,
    #[error("la liste des appareils n'a pas pu être enregistrée : {0}")]
    Enregistrement(#[from] io::Error),
}

/// Ce que l'autre PC colle pour se présenter : qui joindre, où, et le secret à montrer une fois.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invitation {
    pub cle: EndpointId,
    pub secret: [u8; 32],
    pub adresses: Vec<SocketAddr>,
}

pub fn hexa(octets: &[u8]) -> String {
    octets.iter().map(|o| format!("{o:02x}")).collect()
}

pub fn depuis_hexa(texte: &str) -> Option<Vec<u8>> {
    if !texte.len().is_multiple_of(2) || !texte.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    texte
        .as_bytes()
        .chunks(2)
        .map(|deux| {
            let deux = std::str::from_utf8(deux).ok()?;
            u8::from_str_radix(deux, 16).ok()
        })
        .collect()
}

/// Prend les `n` premiers octets et avance, ou rien s'il n'y en a pas assez.
fn prendre<'a>(reste: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (debut, suite) = reste.split_at_checked(n)?;
    *reste = suite;
    Some(debut)
}

impl Invitation {
    /// Le texte à copier sur l'autre PC.
    pub fn texte(&self) -> String {
        let mut octets = Vec::with_capacity(128);
        octets.extend_from_slice(self.cle.as_bytes());
        octets.extend_from_slice(&self.secret);
        for adresse in self.adresses.iter().take(ADRESSES_MAX) {
            match adresse.ip() {
                IpAddr::V4(ip) => {
                    octets.push(4);
                    octets.extend_from_slice(&ip.octets());
                }
                IpAddr::V6(ip) => {
                    octets.push(6);
                    octets.extend_from_slice(&ip.octets());
                }
            }
            octets.extend_from_slice(&adresse.port().to_be_bytes());
        }
        format!("{PREFIXE}{}", hexa(&octets))
    }

    /// Relit le texte collé. Les blancs et retours à la ligne ajoutés par une messagerie sont ignorés.
    ///
    /// # Errors
    /// Le texte n'est pas une invitation complète.
    pub fn lire(texte: &str) -> Result<Self, Erreur> {
        if texte.len() > COLLE_MAX {
            return Err(Erreur::Invitation);
        }
        let compact: String = texte.chars().filter(|c| !c.is_whitespace()).collect();
        Self::decoder(&compact).ok_or(Erreur::Invitation)
    }

    fn decoder(texte: &str) -> Option<Self> {
        if texte.len() > 1024 {
            return None;
        }
        let octets = depuis_hexa(texte.strip_prefix(PREFIXE)?)?;
        let mut reste = octets.as_slice();
        let cle = EndpointId::from_bytes(prendre(&mut reste, 32)?.try_into().ok()?).ok()?;
        let secret: [u8; 32] = prendre(&mut reste, 32)?.try_into().ok()?;
        let mut adresses = Vec::new();
        while !reste.is_empty() {
            let ip = match prendre(&mut reste, 1)? {
                [4] => {
                    let o: [u8; 4] = prendre(&mut reste, 4)?.try_into().ok()?;
                    IpAddr::V4(Ipv4Addr::from(o))
                }
                [6] => {
                    let o: [u8; 16] = prendre(&mut reste, 16)?.try_into().ok()?;
                    IpAddr::V6(Ipv6Addr::from(o))
                }
                _ => return None,
            };
            let port = u16::from_be_bytes(prendre(&mut reste, 2)?.try_into().ok()?);
            if adresses.len() >= ADRESSES_MAX {
                return None;
            }
            adresses.push(SocketAddr::new(ip, port));
        }
        if adresses.is_empty() {
            return None;
        }
        Some(Self {
            cle,
            secret,
            adresses,
        })
    }
}

/// Une adresse est-elle d'un réseau privé (réseau local ou VPN) ? Seules celles-là entrent dans une invitation.
pub fn est_privee(ip: IpAddr) -> bool {
    match ip {
        // 100.64.0.0/10 : la plage des VPN de type Tailscale.
        IpAddr::V4(ip) => ip.is_private() || matches!(ip.octets(), [100, b, ..] if (64..128).contains(&b)),
        IpAddr::V6(ip) => ip.is_unique_local(),
    }
}

/// D'où accepte-t-on une connexion ? Du réseau privé seulement : l'écoute n'est jamais ouverte à Internet, même si
/// la box redirige le port. La boucle locale sert aux essais.
pub fn origine_admise(ip: IpAddr) -> bool {
    ip.is_loopback() || est_privee(ip)
}

/// Compare deux secrets sans s'arrêter au premier octet différent.
fn memes_secrets(a: &[u8; 32], b: &[u8; 32]) -> bool {
    a.iter().zip(b).fold(0u8, |ecart, (x, y)| ecart | (x ^ y)) == 0
}

struct EnAttente {
    secret: [u8; 32],
    expire: Instant,
    rates: u32,
}

/// Garde l'invitation en cours et dit si un secret présenté l'honore. Une invitation ne sert qu'une fois.
#[derive(Default)]
pub struct Guichet {
    attente: Option<EnAttente>,
}

impl Guichet {
    /// Ouvre une invitation ; elle remplace la précédente.
    pub fn ouvrir(&mut self, secret: [u8; 32], maintenant: Instant) {
        self.attente = Some(EnAttente {
            secret,
            expire: maintenant + VALIDITE,
            rates: 0,
        });
    }

    pub fn fermer(&mut self) {
        self.attente = None;
    }

    /// Le temps qui reste à l'invitation en cours.
    pub fn reste(&self, maintenant: Instant) -> Option<Duration> {
        let attente = self.attente.as_ref()?;
        attente
            .expire
            .checked_duration_since(maintenant)
            .filter(|d| !d.is_zero())
    }

    /// Vrai si ce secret est celui de l'invitation en cours, qui est alors consommée.
    pub fn presenter(&mut self, secret: &[u8; 32], maintenant: Instant) -> bool {
        if self.reste(maintenant).is_none() {
            self.attente = None;
            return false;
        }
        let Some(attente) = self.attente.as_mut() else {
            return false;
        };
        if memes_secrets(&attente.secret, secret) {
            self.attente = None;
            return true;
        }
        attente.rates += 1;
        if attente.rates >= ESSAIS_MAX {
            self.attente = None;
        }
        false
    }
}

/// Un PC appairé.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Appareil {
    /// Sa clé publique, qui l'identifie.
    pub cle: String,
    pub nom: String,
    /// Date de l'appairage, en secondes depuis 1970.
    pub ajoute: u64,
    /// Où le joindre ; vide pour un PC qui vient chez toi sans que tu ailles chez lui.
    #[serde(default)]
    pub adresses: Vec<SocketAddr>,
}

/// Le nom donné par l'autre PC n'est pas de confiance : ni caractère de contrôle, ni inversion du sens de lecture,
/// et une longueur bornée.
pub fn nettoyer_nom(nom: &str) -> String {
    let propre: String = nom
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect();
    let court: String = propre.trim().chars().take(NOM_MAX).collect();
    if court.is_empty() {
        "PC sans nom".to_owned()
    } else {
        court
    }
}

/// Les premiers octets d'une clé, lisibles, pour comparer à l'œil.
pub fn empreinte(cle: &str) -> String {
    let debut: Vec<char> = cle.chars().take(16).collect();
    debut
        .chunks(4)
        .map(|bloc| bloc.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join(" ")
}

/// La liste des appareils appairés, dans `appareils.json` du dossier de données.
pub struct Appareils {
    chemin: PathBuf,
    liste: Vec<Appareil>,
}

impl Appareils {
    /// Charge la liste. Un fichier illisible est mis de côté, jamais écrasé ; le second élément le dit.
    pub fn charger(chemin: PathBuf) -> (Self, Option<PathBuf>) {
        let trop_gros = fs::metadata(&chemin).is_ok_and(|m| m.len() > LISTE_MAX);
        let lecture = if trop_gros {
            Ok(Vec::new())
        } else {
            fs::read(&chemin)
        };
        let (liste, mis_de_cote) = match lecture {
            Ok(octets) => match serde_json::from_slice(&octets) {
                Ok(liste) => (liste, None),
                Err(_) => {
                    let ecarte = chemin.with_extension("json.illisible");
                    let deplace = fs::rename(&chemin, &ecarte).ok().map(|()| ecarte);
                    (Vec::new(), deplace)
                }
            },
            Err(_) => (Vec::new(), None),
        };
        (Self { chemin, liste }, mis_de_cote)
    }

    pub fn liste(&self) -> &[Appareil] {
        &self.liste
    }

    pub fn trouver(&self, cle: &str) -> Option<&Appareil> {
        self.liste.iter().find(|a| a.cle == cle)
    }

    /// Ajoute l'appareil, ou remplace celui de même clé.
    ///
    /// # Errors
    /// La liste ne s'enregistre pas.
    pub fn adopter(&mut self, appareil: Appareil) -> Result<(), Erreur> {
        let mut suite: Vec<Appareil> = self
            .liste
            .iter()
            .filter(|a| a.cle != appareil.cle)
            .cloned()
            .collect();
        suite.push(appareil);
        self.enregistrer(suite)
    }

    /// # Errors
    /// La liste ne s'enregistre pas.
    pub fn oublier(&mut self, cle: &str) -> Result<(), Erreur> {
        let suite = self.liste.iter().filter(|a| a.cle != cle).cloned().collect();
        self.enregistrer(suite)
    }

    /// Écrit dans un fichier voisin puis le renomme : la liste reste entière si l'écriture est coupée.
    fn enregistrer(&mut self, liste: Vec<Appareil>) -> Result<(), Erreur> {
        let octets = serde_json::to_vec_pretty(&liste).map_err(io::Error::other)?;
        ecrire_entier(&self.chemin, &octets)?;
        self.liste = liste;
        Ok(())
    }
}

fn ecrire_entier(chemin: &Path, octets: &[u8]) -> io::Result<()> {
    let provisoire = chemin.with_extension("json.nouveau");
    if let Some(dossier) = chemin.parent() {
        fs::create_dir_all(dossier)?;
    }
    fs::write(&provisoire, octets)?;
    fs::rename(&provisoire, chemin).inspect_err(|e| {
        if e.kind() != ErrorKind::NotFound {
            let _ = fs::remove_file(&provisoire);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::SecretKey;

    fn invitation() -> Invitation {
        Invitation {
            cle: SecretKey::from_bytes(&[7; 32]).public(),
            secret: [9; 32],
            adresses: vec![
                "192.168.1.20:47900".parse().unwrap(),
                "[fd00::1]:47900".parse().unwrap(),
            ],
        }
    }

    #[test]
    fn une_invitation_se_relit_telle_quelle_meme_coupee_en_lignes() {
        let texte = invitation().texte();
        let (debut, fin) = texte.split_at(40);
        assert_eq!(
            Invitation::lire(&format!("  {debut}\n{fin} ")).unwrap(),
            invitation()
        );
    }

    #[test]
    fn une_invitation_tronquee_ou_etrangere_est_refusee() {
        let texte = invitation().texte();
        for mauvais in [
            "",
            "bonjour",
            "portail1-",
            "portail1-zz",
            &texte[..80],
            &texte[..texte.len() - 1],
        ] {
            assert!(Invitation::lire(mauvais).is_err(), "accepté : {mauvais}");
        }
        assert!(Invitation::lire(&format!("{PREFIXE}{}", "0".repeat(5000))).is_err());
    }

    #[test]
    fn seules_les_adresses_privees_comptent() {
        for privee in ["192.168.1.2", "10.0.0.1", "172.16.0.1", "100.100.1.1", "fd00::1"] {
            assert!(est_privee(privee.parse().unwrap()), "{privee}");
        }
        for autre in [
            "127.0.0.1",
            "8.8.8.8",
            "169.254.1.1",
            "100.128.0.1",
            "2001:db8::1",
            "::1",
        ] {
            assert!(!est_privee(autre.parse().unwrap()), "{autre}");
        }
    }

    #[test]
    fn une_adresse_publique_n_est_jamais_ecoutee() {
        for admise in ["127.0.0.1", "192.168.1.2", "10.1.2.3", "100.100.1.1"] {
            assert!(origine_admise(admise.parse().unwrap()), "{admise}");
        }
        for refusee in ["8.8.8.8", "203.0.113.7", "2001:db8::1"] {
            assert!(!origine_admise(refusee.parse().unwrap()), "{refusee}");
        }
    }

    #[test]
    fn une_liste_demesuree_est_mise_de_cote() {
        let dossier = std::env::temp_dir().join(format!("portail-gros-{}", std::process::id()));
        fs::create_dir_all(&dossier).unwrap();
        let chemin = dossier.join("appareils.json");
        fs::write(&chemin, vec![b' '; usize::try_from(LISTE_MAX).unwrap() + 1]).unwrap();
        let (appareils, ecarte) = Appareils::charger(chemin);
        assert!(appareils.liste().is_empty());
        assert!(ecarte.is_some());
        fs::remove_dir_all(dossier).unwrap();
    }

    #[test]
    fn une_invitation_ne_sert_qu_une_fois() {
        let (mut guichet, t) = (Guichet::default(), Instant::now());
        guichet.ouvrir([1; 32], t);
        assert!(guichet.presenter(&[1; 32], t));
        assert!(!guichet.presenter(&[1; 32], t));
    }

    #[test]
    fn une_invitation_perimee_est_refusee() {
        let (mut guichet, t) = (Guichet::default(), Instant::now());
        guichet.ouvrir([1; 32], t);
        assert!(!guichet.presenter(&[1; 32], t + VALIDITE + Duration::from_secs(1)));
    }

    #[test]
    fn cinq_secrets_faux_retirent_l_invitation() {
        let (mut guichet, t) = (Guichet::default(), Instant::now());
        guichet.ouvrir([1; 32], t);
        for _ in 0..ESSAIS_MAX {
            assert!(!guichet.presenter(&[2; 32], t));
        }
        assert!(!guichet.presenter(&[1; 32], t));
    }

    #[test]
    fn un_nom_hostile_est_nettoye() {
        assert_eq!(nettoyer_nom("  PC\u{202e}de\nPaul\u{0}  "), "PCdePaul");
        assert_eq!(nettoyer_nom("\u{200b}"), "PC sans nom");
        assert_eq!(nettoyer_nom(&"a".repeat(500)).len(), NOM_MAX);
    }

    fn appareil(cle: &str, nom: &str) -> Appareil {
        Appareil {
            cle: cle.to_owned(),
            nom: nom.to_owned(),
            ajoute: 1_796_976_000,
            adresses: Vec::new(),
        }
    }

    #[test]
    fn les_appareils_restent_apres_un_redemarrage_et_s_oublient() {
        let dossier = std::env::temp_dir().join(format!("portail-appareils-{}", std::process::id()));
        let chemin = dossier.join("appareils.json");
        let (mut appareils, _) = Appareils::charger(chemin.clone());
        appareils.adopter(appareil("aa", "Bureau")).unwrap();
        appareils.adopter(appareil("bb", "Salon")).unwrap();
        appareils.adopter(appareil("aa", "Bureau 2")).unwrap();

        let (mut relus, ecarte) = Appareils::charger(chemin.clone());
        assert!(ecarte.is_none());
        assert_eq!(relus.liste().len(), 2);
        assert_eq!(relus.trouver("aa").unwrap().nom, "Bureau 2");
        relus.oublier("aa").unwrap();
        assert!(Appareils::charger(chemin.clone()).0.trouver("aa").is_none());

        fs::write(&chemin, b"abime").unwrap();
        let (vides, ecarte) = Appareils::charger(chemin);
        assert!(vides.liste().is_empty());
        assert_eq!(fs::read(ecarte.unwrap()).unwrap(), b"abime");
        fs::remove_dir_all(dossier).unwrap();
    }
}
