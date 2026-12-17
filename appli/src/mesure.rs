//! La mesure à l'écran pendant une session : le débit des images reçues, et le délai entre une question posée au PC
//! regardé et l'image qui y répond, dessinée ici. Une seule horloge, celle de ce PC : les deux PC n'ont pas à être à
//! la même heure.

use std::time::{Duration, Instant};

use serde::Serialize;

/// Questions sans réponse gardées : au-delà, on n'en pose plus tant que rien ne revient.
const EN_ROUTE_MAX: usize = 8;
/// Sans relevé depuis ce délai, la mesure était masquée : tout ce qui date d'avant est oublié.
const PERIME: Duration = Duration::from_secs(3);

/// Ce que montre la fenêtre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Releve {
    /// En millisecondes ; absent tant qu'aucune réponse n'est arrivée.
    pub delai: Option<u32>,
    /// Débit des images depuis le relevé précédent, en kilobits par seconde ; absent au premier relevé.
    pub debit: Option<u32>,
}

/// Les comptes d'une session.
#[derive(Default)]
pub struct Compteur {
    octets: u64,
    depuis: Option<Instant>,
    derniere: u32,
    /// Les questions sans réponse, la plus ancienne d'abord : numéro et heure de départ.
    en_route: Vec<(u32, Instant)>,
    delai: Option<Duration>,
}

impl Compteur {
    /// Des octets d'image sont arrivés.
    pub fn recu(&mut self, octets: usize) {
        self.octets = self
            .octets
            .saturating_add(u64::try_from(octets).unwrap_or(u64::MAX));
    }

    /// L'image qui répond à la question `numero` est dessinée. Un numéro inconnu ne compte pas.
    pub fn revenue(&mut self, numero: u32, maintenant: Instant) {
        let Some(place) = self.en_route.iter().position(|(n, _)| *n == numero) else {
            return;
        };
        // Les questions plus anciennes sont dépassées par cette réponse.
        if let Some((_, depart)) = self.en_route.drain(..=place).next_back() {
            self.delai = Some(maintenant.saturating_duration_since(depart));
        }
    }

    /// Relève la mesure, et rend le numéro de la question à poser maintenant, s'il y en a une.
    pub fn relever(&mut self, maintenant: Instant) -> (Releve, Option<u32>) {
        let duree = self
            .depuis
            .map(|depuis| maintenant.saturating_duration_since(depuis))
            .filter(|duree| !duree.is_zero() && *duree <= PERIME);
        if duree.is_none() {
            self.en_route.clear();
            self.delai = None;
        }
        // Une réponse qui tarde compte déjà : le délai affiché grandit tant qu'elle n'arrive pas.
        let attente = self
            .en_route
            .first()
            .map(|(_, depart)| maintenant.saturating_duration_since(*depart));
        let releve = Releve {
            delai: self
                .delai
                .map(|dernier| attente.map_or(dernier, |attente| attente.max(dernier)))
                .map(|delai| u32::try_from(delai.as_millis()).unwrap_or(u32::MAX)),
            debit: duree.map(|duree| {
                // Des octets par milliseconde, fois huit : des kilobits par seconde.
                let kilobits = u128::from(self.octets) * 8 / duree.as_millis().max(1);
                u32::try_from(kilobits).unwrap_or(u32::MAX)
            }),
        };
        self.octets = 0;
        self.depuis = Some(maintenant);
        let question = (self.en_route.len() < EN_ROUTE_MAX).then(|| {
            // Zéro veut dire « pas de question » chez le PC regardé.
            self.derniere = self.derniere.wrapping_add(1).max(1);
            self.en_route.push((self.derniere, maintenant));
            self.derniere
        });
        (releve, question)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECONDE: Duration = Duration::from_secs(1);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn le_premier_releve_ne_dit_rien_et_pose_une_question() {
        let mut compteur = Compteur::default();
        compteur.recu(5_000_000);
        let (releve, question) = compteur.relever(Instant::now());
        assert_eq!(
            releve,
            Releve {
                delai: None,
                debit: None
            }
        );
        assert_eq!(question, Some(1));
    }

    #[test]
    fn le_delai_va_de_la_question_a_l_image_dessinee() {
        let mut compteur = Compteur::default();
        let debut = Instant::now();
        let (_, question) = compteur.relever(debut);
        compteur.revenue(question.unwrap(), debut + ms(42));
        assert_eq!(compteur.relever(debut + SECONDE).0.delai, Some(42));
    }

    #[test]
    fn le_debit_compte_les_octets_depuis_le_releve_precedent() {
        let mut compteur = Compteur::default();
        let debut = Instant::now();
        compteur.relever(debut);
        compteur.recu(1_000_000);
        compteur.recu(500_000);
        // 1,5 million d'octets en une seconde : 12 000 kilobits par seconde.
        assert_eq!(compteur.relever(debut + SECONDE).0.debit, Some(12_000));
        assert_eq!(compteur.relever(debut + 2 * SECONDE).0.debit, Some(0));
    }

    #[test]
    fn une_reponse_qui_tarde_fait_grandir_le_delai() {
        let mut compteur = Compteur::default();
        let debut = Instant::now();
        let (_, premiere) = compteur.relever(debut);
        compteur.revenue(premiere.unwrap(), debut + ms(20));
        compteur.relever(debut + SECONDE);
        assert_eq!(compteur.relever(debut + 2 * SECONDE).0.delai, Some(1000));
        assert_eq!(compteur.relever(debut + 3 * SECONDE).0.delai, Some(2000));
    }

    #[test]
    fn un_pc_qui_ne_repond_jamais_ne_donne_pas_de_delai() {
        let mut compteur = Compteur::default();
        let debut = Instant::now();
        for seconde in 0..20 {
            let (releve, _) = compteur.relever(debut + seconde * SECONDE);
            assert_eq!(releve.delai, None);
        }
        assert_eq!(compteur.en_route.len(), EN_ROUTE_MAX);
    }

    #[test]
    fn une_reponse_depasse_les_questions_plus_anciennes() {
        let mut compteur = Compteur::default();
        let debut = Instant::now();
        compteur.relever(debut);
        let (_, deuxieme) = compteur.relever(debut + SECONDE);
        compteur.revenue(deuxieme.unwrap(), debut + SECONDE + ms(30));
        assert!(compteur.en_route.is_empty());
        assert_eq!(compteur.relever(debut + 2 * SECONDE).0.delai, Some(30));
    }

    #[test]
    fn un_numero_inconnu_ne_change_rien() {
        let mut compteur = Compteur::default();
        let debut = Instant::now();
        compteur.relever(debut);
        compteur.revenue(77, debut + ms(1));
        assert_eq!(compteur.relever(debut + SECONDE).0.delai, None);
        assert_eq!(compteur.en_route.len(), 2);
    }

    #[test]
    fn apres_un_long_silence_tout_repart_de_zero() {
        let mut compteur = Compteur::default();
        let debut = Instant::now();
        let (_, question) = compteur.relever(debut);
        compteur.revenue(question.unwrap(), debut + ms(10));
        compteur.recu(900_000);
        let (releve, _) = compteur.relever(debut + 60 * SECONDE);
        assert_eq!(
            releve,
            Releve {
                delai: None,
                debit: None
            }
        );
        assert_eq!(compteur.en_route.len(), 1);
    }
}
