//! La capture de l'écran principal (DXGI Desktop Duplication) et son encodage H.264 par un encodeur matériel
//! (Media Foundation), entièrement sur la carte graphique. Ni curseur, ni son, ni second écran. L'écran de connexion
//! et les demandes d'administrateur restent hors d'atteinte : l'image s'y fige, puis reprend.

use std::mem::ManuallyDrop;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D10::ID3D10Multithread;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{GUID, Interface};

use crate::video::{Image, Ordres, a_un_sps, taille_encodee};

const IMAGES_PAR_SECONDE: u32 = 60;
const DEBIT: u32 = 20_000_000;
/// Textures NV12 en rotation : l'encodeur travaille encore sur les précédentes.
const TEXTURES: usize = 4;

type Resultat<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

struct Ecran {
    device: ID3D11Device,
    contexte: ID3D11DeviceContext,
    sortie: IDXGIOutput1,
    duplication: Option<IDXGIOutputDuplication>,
    /// La taille de l'écran, puis celle de l'image encodée.
    source: (u32, u32),
    cible: (u32, u32),
    video: ID3D11VideoContext,
    processeur: ID3D11VideoProcessor,
    copie: ID3D11Texture2D,
    entree: ID3D11VideoProcessorInputView,
    nv12: Vec<(ID3D11Texture2D, ID3D11VideoProcessorOutputView)>,
    /// Aucune image prise depuis l'ouverture : la première compte même si seul le curseur a bougé.
    vierge: bool,
}

/// L'écran principal : sa carte graphique et sa sortie.
#[allow(unsafe_code)]
fn ecran_principal() -> Resultat<(IDXGIAdapter1, IDXGIOutput)> {
    // SAFETY : énumération DXGI ; chaque objet rendu est possédé par son enveloppe.
    unsafe {
        let usine: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut a = 0;
        while let Ok(carte) = usine.EnumAdapters1(a) {
            let mut s = 0;
            while let Ok(sortie) = carte.EnumOutputs(s) {
                let d = sortie.GetDesc()?;
                let r = d.DesktopCoordinates;
                if d.AttachedToDesktop.as_bool() && r.left == 0 && r.top == 0 {
                    return Ok((carte, sortie));
                }
                s += 1;
            }
            a += 1;
        }
    }
    Err("aucun écran principal trouvé".into())
}

#[allow(unsafe_code)]
fn ouvrir_ecran() -> Resultat<Ecran> {
    let (carte, sortie) = ecran_principal()?;
    // SAFETY : appels D3D11 et DXGI avec des pointeurs vers des variables locales vivantes.
    unsafe {
        let mut device = None;
        let mut contexte = None;
        D3D11CreateDevice(
            &carte,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut contexte),
        )?;
        let device: ID3D11Device = device.ok_or("pas de périphérique Direct3D")?;
        let contexte: ID3D11DeviceContext = contexte.ok_or("pas de contexte Direct3D")?;
        let _ = device.cast::<ID3D10Multithread>()?.SetMultithreadProtected(true);

        let sortie: IDXGIOutput1 = sortie.cast()?;
        let duplication = sortie.DuplicateOutput(&device)?;
        let mode = duplication.GetDesc().ModeDesc;
        let source = (mode.Width, mode.Height);
        let cible = taille_encodee(source.0, source.1);

        let video_device: ID3D11VideoDevice = device.cast()?;
        let video: ID3D11VideoContext = contexte.cast()?;
        let cadence = DXGI_RATIONAL {
            Numerator: IMAGES_PAR_SECONDE,
            Denominator: 1,
        };
        let enumerateur =
            video_device.CreateVideoProcessorEnumerator(&D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: cadence,
                InputWidth: source.0,
                InputHeight: source.1,
                OutputFrameRate: cadence,
                OutputWidth: cible.0,
                OutputHeight: cible.1,
                Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
            })?;
        let processeur = video_device.CreateVideoProcessor(&enumerateur, 0)?;

        let texture = |taille: (u32, u32), format, liaisons: i32| -> Resultat<ID3D11Texture2D> {
            let mut t = None;
            device.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: taille.0,
                    Height: taille.1,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: format,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: liaisons as u32,
                    CPUAccessFlags: 0,
                    MiscFlags: 0,
                },
                None,
                Some(&mut t),
            )?;
            Ok(t.ok_or("texture non créée")?)
        };

        let copie = texture(
            source,
            DXGI_FORMAT_B8G8R8A8_UNORM,
            D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0,
        )?;
        let mut entree = None;
        video_device.CreateVideoProcessorInputView(
            &copie,
            &enumerateur,
            &D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                FourCC: 0,
                ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                Anonymous: Default::default(),
            },
            Some(&mut entree),
        )?;

        let mut nv12 = Vec::new();
        for _ in 0..TEXTURES {
            let t = texture(cible, DXGI_FORMAT_NV12, D3D11_BIND_RENDER_TARGET.0)?;
            let mut vue = None;
            video_device.CreateVideoProcessorOutputView(
                &t,
                &enumerateur,
                &D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                    ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                    Anonymous: Default::default(),
                },
                Some(&mut vue),
            )?;
            nv12.push((t, vue.ok_or("vue de sortie non créée")?));
        }

        Ok(Ecran {
            device,
            contexte,
            sortie,
            duplication: Some(duplication),
            source,
            cible,
            video,
            processeur,
            copie,
            entree: entree.ok_or("vue d'entrée non créée")?,
            nv12,
            vierge: true,
        })
    }
}

/// Ce que donne une tentative de prise.
enum Prise {
    Nouvelle,
    Rien,
    /// L'écran a changé de taille : il faut tout rouvrir.
    Retaille,
}

impl Ecran {
    /// Copie l'écran s'il a changé, en attendant quelques millisecondes au plus.
    #[allow(unsafe_code)]
    fn prendre(&mut self) -> Resultat<Prise> {
        if self.duplication.is_none() {
            // L'écran de connexion et l'UAC refusent la capture : on réessaie jusqu'à leur départ.
            // SAFETY : le périphérique et la sortie vivent aussi longtemps que `self`.
            match unsafe { self.sortie.DuplicateOutput(&self.device) } {
                Ok(d) => {
                    // SAFETY : lecture de la description d'une duplication valide.
                    let mode = unsafe { d.GetDesc() }.ModeDesc;
                    if (mode.Width, mode.Height) != self.source {
                        return Ok(Prise::Retaille);
                    }
                    self.duplication = Some(d);
                    self.vierge = true;
                }
                Err(_) => {
                    std::thread::sleep(Duration::from_millis(200));
                    return Ok(Prise::Rien);
                }
            }
        }
        let Some(duplication) = self.duplication.as_ref() else {
            return Ok(Prise::Rien);
        };
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut ressource = None;
        // SAFETY : pointeurs vers des variables locales ; chaque image prise est rendue.
        unsafe {
            match duplication.AcquireNextFrame(5, &mut info, &mut ressource) {
                Ok(()) => {}
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(Prise::Rien),
                Err(e) if e.code() == DXGI_ERROR_ACCESS_LOST => {
                    self.duplication = None;
                    return Ok(Prise::Rien);
                }
                Err(e) => return Err(e.into()),
            }
            // Heure de présentation nulle : seul le curseur a bougé.
            if info.LastPresentTime == 0 && !self.vierge {
                duplication.ReleaseFrame()?;
                return Ok(Prise::Rien);
            }
            let bureau: ID3D11Texture2D = ressource.ok_or("image sans contenu")?.cast()?;
            self.contexte.CopyResource(&self.copie, &bureau);
            duplication.ReleaseFrame()?;
        }
        self.vierge = false;
        Ok(Prise::Nouvelle)
    }

    /// Convertit la dernière image copiée en NV12 dans la texture `rang`.
    #[allow(unsafe_code)]
    fn convertir(&self, rang: usize) -> Resultat<&ID3D11Texture2D> {
        let (texture, vue) = self.nv12.get(rang).ok_or("texture absente")?;
        let flux = [D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            pInputSurface: ManuallyDrop::new(Some(self.entree.clone())),
            ..Default::default()
        }];
        // SAFETY : vues créées sur ce périphérique ; la référence d'entrée est relâchée juste après.
        let resultat = unsafe { self.video.VideoProcessorBlt(&self.processeur, vue, 0, &flux) };
        let [mut flux] = flux;
        // SAFETY : la valeur n'est plus lue ensuite.
        unsafe { ManuallyDrop::drop(&mut flux.pInputSurface) };
        resultat?;
        Ok(texture)
    }
}

#[allow(unsafe_code)]
fn type_video(sous_type: GUID, (largeur, hauteur): (u32, u32)) -> Resultat<IMFMediaType> {
    // SAFETY : création et remplissage d'un type de média neuf.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, &sous_type)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, (u64::from(largeur) << 32) | u64::from(hauteur))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, (u64::from(IMAGES_PAR_SECONDE) << 32) | 1)?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        Ok(t)
    }
}

const SANS_ENCODEUR: &str =
    "ce PC n'a pas d'encodeur vidéo matériel utilisable : son écran ne peut pas être envoyé";

/// L'encodeur H.264 matériel qui accepte la carte de l'écran.
#[allow(unsafe_code)]
fn encodeur_materiel(device: &ID3D11Device) -> Resultat<(IMFTransform, IMFDXGIDeviceManager)> {
    // SAFETY : énumération puis activation d'un MFT ; le tableau rendu est libéré par CoTaskMemFree après que
    // chaque élément en a été sorti.
    unsafe {
        let entree = MFT_REGISTER_TYPE_INFO {
            guidMajorType: MFMediaType_Video,
            guidSubtype: MFVideoFormat_NV12,
        };
        let sortie = MFT_REGISTER_TYPE_INFO {
            guidMajorType: MFMediaType_Video,
            guidSubtype: MFVideoFormat_H264,
        };
        let mut liste: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut nombre = 0;
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&entree),
            Some(&sortie),
            &mut liste,
            &mut nombre,
        )?;
        let mut activations: Vec<IMFActivate> = Vec::new();
        for i in 0..nombre as usize {
            if let Some(a) = std::ptr::read(liste.add(i)) {
                activations.push(a);
            }
        }
        CoTaskMemFree(Some(liste.cast()));

        let mut gestionnaire = None;
        let mut jeton = 0;
        MFCreateDXGIDeviceManager(&mut jeton, &mut gestionnaire)?;
        let gestionnaire: IMFDXGIDeviceManager = gestionnaire.ok_or("pas de gestionnaire DXGI")?;
        gestionnaire.ResetDevice(device, jeton)?;

        // Plusieurs cartes peuvent proposer un encodeur : le premier qui accepte celle de l'écran.
        for activation in activations {
            let Ok(mft) = activation.ActivateObject::<IMFTransform>() else {
                continue;
            };
            let attributs = mft.GetAttributes()?;
            attributs.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
            attributs.SetUINT32(&MF_LOW_LATENCY, 1)?;
            if mft
                .ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, gestionnaire.as_raw() as usize)
                .is_ok()
            {
                return Ok((mft, gestionnaire));
            }
        }
    }
    Err(SANS_ENCODEUR.into())
}

#[allow(unsafe_code)]
fn regler(mft: &IMFTransform, taille: (u32, u32)) -> Resultat<()> {
    // SAFETY : réglages d'un MFT valide avec des valeurs locales.
    unsafe {
        let sortie = type_video(MFVideoFormat_H264, taille)?;
        sortie.SetUINT32(&MF_MT_AVG_BITRATE, DEBIT)?;
        sortie.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
        mft.SetOutputType(0, &sortie, 0)?;
        mft.SetInputType(0, &type_video(MFVideoFormat_NV12, taille)?, 0)?;

        let codec: ICodecAPI = mft.cast()?;
        let reglages: [(GUID, VARIANT); 4] = [
            (CODECAPI_AVLowLatencyMode, true.into()),
            (
                CODECAPI_AVEncCommonRateControlMode,
                (eAVEncCommonRateControlMode_CBR.0 as u32).into(),
            ),
            (CODECAPI_AVEncCommonMeanBitRate, DEBIT.into()),
            (CODECAPI_AVEncMPVGOPSize, (IMAGES_PAR_SECONDE * 10).into()),
        ];
        for (cle, valeur) in reglages {
            // Un encodeur qui refuse un réglage garde le sien.
            let _ = codec.SetValue(&cle, &valeur);
        }
        Ok(())
    }
}

/// Demande à l'encodeur que la prochaine image soit complète.
#[allow(unsafe_code)]
fn forcer_image_cle(mft: &IMFTransform) {
    if let Ok(codec) = mft.cast::<ICodecAPI>() {
        let oui: VARIANT = 1u32.into();
        // SAFETY : réglage d'un MFT valide avec une valeur locale.
        let _ = unsafe { codec.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &oui) };
    }
}

/// Une image encodée et son heure de prise, ou rien si l'encodeur a changé son format de sortie.
#[allow(unsafe_code)]
fn lire_sortie(mft: &IMFTransform) -> Resultat<Option<(i64, Image)>> {
    // SAFETY : l'encodeur matériel fournit l'échantillon ; le tampon est déverrouillé après copie.
    unsafe {
        let mut tampons = [MFT_OUTPUT_DATA_BUFFER::default()];
        let mut etat = 0;
        let resultat = mft.ProcessOutput(0, &mut tampons, &mut etat);
        let [tampon] = tampons;
        let echantillon = ManuallyDrop::into_inner(tampon.pSample);
        drop(ManuallyDrop::into_inner(tampon.pEvents));
        match resultat {
            Ok(()) => {}
            Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                let t = mft.GetOutputAvailableType(0, 0)?;
                mft.SetOutputType(0, &t, 0)?;
                return Ok(None);
            }
            Err(e) => return Err(e.into()),
        }
        let echantillon = echantillon.ok_or("sortie vide")?;
        // Sans heure, l'image est tenue pour la plus récente.
        let temps = echantillon.GetSampleTime().unwrap_or(i64::MAX);
        let cle = echantillon.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) == 1;
        let contigu = echantillon.ConvertToContiguousBuffer()?;
        let mut debut = std::ptr::null_mut();
        let mut longueur = 0;
        contigu.Lock(&mut debut, None, Some(&mut longueur))?;
        let mut octets = std::slice::from_raw_parts(debut, longueur as usize).to_vec();
        contigu.Unlock()?;

        // Le décodeur a besoin des paramètres avec chaque image complète.
        if cle && !a_un_sps(&octets) {
            let t = mft.GetOutputCurrentType(0)?;
            let taille = t.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER)?;
            let mut entete = vec![0u8; taille as usize];
            t.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut entete, None)?;
            entete.extend_from_slice(&octets);
            octets = entete;
        }
        Ok(Some((
            temps,
            Image {
                cle,
                repond: None,
                octets,
            },
        )))
    }
}

#[allow(unsafe_code)]
fn soumettre(mft: &IMFTransform, texture: &ID3D11Texture2D, temps: i64) -> Resultat<()> {
    // SAFETY : la texture reste vivante dans `Ecran` tant que l'encodeur tourne.
    unsafe {
        let tampon = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, texture, 0, false)?;
        tampon.SetCurrentLength(tampon.cast::<IMF2DBuffer>()?.GetContiguousLength()?)?;
        let echantillon = MFCreateSample()?;
        echantillon.AddBuffer(&tampon)?;
        echantillon.SetSampleTime(temps)?;
        echantillon.SetSampleDuration(10_000_000 / i64::from(IMAGES_PAR_SECONDE))?;
        mft.ProcessInput(0, &echantillon, 0)?;
    }
    Ok(())
}

/// Le genre du prochain événement de l'encodeur, sans attendre.
#[allow(unsafe_code)]
fn evenement(file: &IMFMediaEventGenerator) -> Resultat<Option<u32>> {
    // SAFETY : lecture non bloquante de la file d'événements d'un MFT valide.
    unsafe {
        match file.GetEvent(MF_EVENT_FLAG_NO_WAIT) {
            Ok(e) => Ok(Some(e.GetType()?)),
            Err(e) if e.code() == MF_E_NO_EVENTS_AVAILABLE => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
}

/// Capture et encode jusqu'à l'ordre d'arrêt, ou la taille de l'écran qui change (vrai : à rouvrir).
#[allow(unsafe_code)]
fn une_passe(ordres: &Ordres, envoyer: &mut dyn FnMut(Image) -> bool) -> Resultat<bool> {
    let mut ecran = ouvrir_ecran()?;
    let (mft, _gestionnaire) = encodeur_materiel(&ecran.device)?;
    regler(&mft, ecran.cible)?;
    let file: IMFMediaEventGenerator = mft.cast()?;
    // SAFETY : messages de début de flux sans paramètre.
    unsafe {
        mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
        mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
    }

    let depart = Instant::now();
    let intervalle = Duration::from_micros(1_000_000 / u64::from(IMAGES_PAR_SECONDE));
    let mut derniere = depart.checked_sub(intervalle).unwrap_or(depart);
    let mut rang = 0;
    let mut demandes = 0u32;
    let mut prise_faite = false;
    // La question de délai prise en charge : l'heure de l'image qui la portera, et son numéro.
    let mut a_repondre: Option<(i64, u32)> = None;
    while !ordres.arret.load(Ordering::Relaxed) {
        // On vide la file sans attendre : une image encodée ne reste jamais bloquée derrière un écran immobile.
        while let Some(genre) = evenement(&file)? {
            if genre == METransformNeedInput.0 as u32 {
                demandes += 1;
            } else if genre == METransformHaveOutput.0 as u32
                && let Some((temps, mut image)) = lire_sortie(&mft)?
            {
                if let Some((depuis, numero)) = a_repondre
                    && temps >= depuis
                {
                    image.repond = Some(numero);
                    a_repondre = None;
                }
                if !envoyer(image) {
                    return Ok(false);
                }
            }
        }
        if demandes == 0 || derniere.elapsed() < intervalle {
            std::thread::sleep(Duration::from_millis(1));
            continue;
        }
        // Un écran immobile ne donne rien : la dernière image est rejouée si l'autre en demande une complète, ou
        // mesure son délai.
        let rejouer =
            prise_faite && (ordres.cle.load(Ordering::Relaxed) || ordres.sonde.load(Ordering::Relaxed) != 0);
        match ecran.prendre()? {
            Prise::Retaille => return Ok(true),
            Prise::Rien if !rejouer => continue,
            Prise::Rien => {}
            Prise::Nouvelle => prise_faite = true,
        }
        if ordres.cle.swap(false, Ordering::Relaxed) {
            forcer_image_cle(&mft);
        }
        derniere = Instant::now();
        let temps = i64::try_from(depart.elapsed().as_nanos() / 100)?;
        let numero = ordres.sonde.swap(0, Ordering::Relaxed);
        if numero != 0 {
            a_repondre = Some((temps, numero));
        }
        soumettre(&mft, ecran.convertir(rang)?, temps)?;
        rang = (rang + 1) % TEXTURES;
        demandes -= 1;
    }
    Ok(false)
}

/// Capture et encode jusqu'à l'ordre d'arrêt, ou jusqu'à ce que `envoyer` renvoie faux. Bloquant : à lancer sur son
/// propre fil.
///
/// # Errors
/// Pas d'écran, pas d'encodeur matériel, ou un refus de Windows : le texte dit lequel.
#[allow(unsafe_code)]
pub fn diffuser(ordres: &Ordres, mut envoyer: impl FnMut(Image) -> bool) -> Result<(), String> {
    // SAFETY : initialisation de COM pour ce fil, défaite à la fin.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
        .ok()
        .map_err(|e| e.to_string())?;
    // SAFETY : démarrage de Media Foundation, arrêté à la fin.
    let resultat = unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }
        .map_err(|e| e.to_string())
        .and_then(|()| {
            let fin = loop {
                match une_passe(ordres, &mut envoyer) {
                    Ok(true) => {}
                    Ok(false) => break Ok(()),
                    Err(e) => break Err(format!("la capture de l'écran a échoué : {e}")),
                }
            };
            // SAFETY : tous les objets Media Foundation de la passe sont relâchés.
            let _ = unsafe { MFShutdown() };
            fin
        });
    // SAFETY : pendant du CoInitializeEx ci-dessus.
    unsafe { CoUninitialize() };
    resultat
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows ne duplique un écran qu'une fois par processus : ces essais passent l'un après l'autre.
    static UN_SEUL_ECRAN: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Demande une vraie carte graphique et un bureau ouvert : `cargo test -- --ignored` sur un PC.
    #[test]
    #[ignore = "demande un écran et un encodeur matériel"]
    fn la_premiere_image_est_complete_meme_sur_un_ecran_immobile() {
        let _ecran = UN_SEUL_ECRAN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let ordres = Ordres::default();
        let debut = Instant::now();
        let mut premiere = None;
        diffuser(&ordres, |image| {
            premiere = Some(image);
            false
        })
        .unwrap();
        let image = premiere.unwrap();
        assert!(image.cle);
        assert!(a_un_sps(&image.octets));
        assert!(debut.elapsed() < Duration::from_secs(10));
    }

    /// Comme l'essai précédent : un écran et une carte graphique, `cargo test -- --ignored` sur un PC.
    #[test]
    #[ignore = "demande un écran et un encodeur matériel"]
    fn une_question_de_delai_recoit_son_image_meme_sur_un_ecran_immobile() {
        let _ecran = UN_SEUL_ECRAN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let ordres = Ordres::default();
        let fini = std::sync::atomic::AtomicBool::new(false);
        let (mut posee, mut repondue) = (None, None);
        std::thread::scope(|fils| {
            // Sans image qui réponde, l'essai s'arrête au lieu de rester bloqué.
            fils.spawn(|| {
                let debut = Instant::now();
                while !fini.load(Ordering::Relaxed) && debut.elapsed() < Duration::from_secs(10) {
                    std::thread::sleep(Duration::from_millis(20));
                }
                ordres.arret.store(true, Ordering::Relaxed);
            });
            diffuser(&ordres, |image| match posee {
                None => {
                    posee = Some(Instant::now());
                    ordres.sonde.store(7, Ordering::Relaxed);
                    true
                }
                Some(depart) if image.repond == Some(7) => {
                    repondue = Some(depart.elapsed());
                    false
                }
                Some(_) => true,
            })
            .unwrap();
            fini.store(true, Ordering::Relaxed);
        });
        assert!(repondue.unwrap() < Duration::from_secs(1));
    }
}
