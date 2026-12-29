//! OCR in Rust puro con i crate `ocrs` e `rten`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use ocrs::{ImageSource, OcrEngineParams};
use rten::Model;
use serde::Serialize;
use tokio::io::AsyncWriteExt;

use crate::imaging;
use crate::mrz;
use crate::scan::{OcrEngine, OcrError};

/// Modello ufficiale che individua il testo (circa 2,5 MB).
pub const DETECTION_MODEL_URL: &str =
    "https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx";
/// Modello ufficiale che riconosce il testo (circa 9,7 MB).
pub const RECOGNITION_MODEL_URL: &str =
    "https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx";
/// Attribuzione richiesta dalla licenza dei pesi.
pub const MODELS_ATTRIBUTION: &str = "Modelli OCR: ocrs-models di Robert Knight, licenza CC BY-SA 4.0 (https://huggingface.co/robertknight/ocrs)";

const MRZ_CHARS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789<";

struct ModelSpec {
    file: &'static str,
    url: String,
    /// Sotto questa soglia la risposta non può essere il modello.
    min_bytes: u64,
}

fn official_models() -> [ModelSpec; 2] {
    [
        ModelSpec {
            file: "text-detection.onnx",
            url: DETECTION_MODEL_URL.to_string(),
            min_bytes: 1_000_000,
        },
        ModelSpec {
            file: "text-recognition.onnx",
            url: RECOGNITION_MODEL_URL.to_string(),
            min_bytes: 4_000_000,
        },
    ]
}

/// Avanzamento del download dei modelli.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub file: &'static str,
    /// Indice del file, da 0.
    pub index: usize,
    pub count: usize,
    pub downloaded: u64,
    pub total: Option<u64>,
}

/// Vero se entrambi i modelli sono già nella directory.
pub fn models_present(dir: &Path) -> bool {
    official_models().iter().all(|m| dir.join(m.file).is_file())
}

/// Scarica in `dir` i modelli mancanti. Ogni file compare solo a download completo.
pub async fn ensure_models(
    dir: &Path,
    mut progress: impl FnMut(DownloadProgress) + Send,
) -> Result<(), OcrError> {
    ensure(dir, &official_models(), &mut progress).await
}

async fn ensure(
    dir: &Path,
    models: &[ModelSpec],
    progress: &mut (dyn FnMut(DownloadProgress) + Send),
) -> Result<(), OcrError> {
    tokio::fs::create_dir_all(dir).await?;
    let client = alloggiati_http::client_builder()
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(60))
        .build()
        .map_err(download_error)?;
    for (index, model) in models.iter().enumerate() {
        let target = dir.join(model.file);
        if tokio::fs::try_exists(&target).await? {
            continue;
        }
        let partial = Partial::new(dir, model.file);
        let mut report = |downloaded, total| {
            progress(DownloadProgress {
                file: model.file,
                index,
                count: models.len(),
                downloaded,
                total,
            });
        };
        download(&client, model, &partial.0, &mut report).await?;
        tokio::fs::rename(&partial.0, &target).await?;
    }
    Ok(())
}

/// File temporaneo eliminato se il download fallisce o viene annullato.
struct Partial(PathBuf);

impl Partial {
    fn new(dir: &Path, file: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        Self(dir.join(format!("{file}.{}-{n}.part", std::process::id())))
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        // Dopo la rinomina il file non c'è più: l'errore è atteso.
        let _ = std::fs::remove_file(&self.0);
    }
}

async fn download(
    client: &reqwest::Client,
    model: &ModelSpec,
    path: &Path,
    report: &mut (dyn FnMut(u64, Option<u64>) + Send),
) -> Result<(), OcrError> {
    let mut response = client
        .get(&model.url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(download_error)?;
    let total = response.content_length();
    let mut file = tokio::fs::File::create(path).await?;
    let mut downloaded = 0u64;
    report(0, total);
    while let Some(chunk) = response.chunk().await.map_err(download_error)? {
        // Pagine di errore HTML/XML/JSON servite con stato 200: un protobuf non inizia mai così.
        if downloaded == 0 && matches!(chunk.first(), Some(b'<' | b'{')) {
            return Err(OcrError::Download(
                "il file ricevuto non è un modello".into(),
            ));
        }
        file.write_all(&chunk).await?;
        downloaded += chunk.len() as u64;
        report(downloaded, total);
    }
    if downloaded < model.min_bytes || total.is_some_and(|t| t != downloaded) {
        return Err(OcrError::Download("file incompleto".into()));
    }
    // `sync_all` non riporta l'errore dell'ultima scrittura (per esempio disco pieno).
    file.flush().await?;
    file.sync_all().await?;
    Ok(())
}

fn download_error(error: reqwest::Error) -> OcrError {
    OcrError::Download(if error.is_timeout() {
        "tempo scaduto".into()
    } else if let Some(status) = error.status() {
        format!("il server ha risposto {status}")
    } else if error.is_connect() {
        "connessione non riuscita".into()
    } else {
        error.without_url().to_string()
    })
}

/// Motore OCR locale. Clonarlo costa poco: i modelli sono condivisi.
#[derive(Clone)]
pub struct OcrsEngine {
    inner: Arc<Engines>,
}

struct Engines {
    /// Individua le righe e legge il testo libero.
    general: ocrs::OcrEngine,
    /// Rilegge le stesse righe con il solo alfabeto della MRZ.
    mrz: ocrs::OcrEngine,
}

impl OcrsEngine {
    /// Carica i modelli da `dir` (vedi [`ensure_models`]). Operazione bloccante.
    pub fn load(dir: &Path) -> Result<Self, OcrError> {
        if !models_present(dir) {
            return Err(OcrError::ModelsMissing);
        }
        let [detection, recognition] = official_models().map(|m| dir.join(m.file));
        let load =
            |path: &Path| Model::load_file(path).map_err(|e| OcrError::ModelLoad(e.to_string()));
        let build =
            |params| ocrs::OcrEngine::new(params).map_err(|e| OcrError::ModelLoad(e.to_string()));
        let general = build(OcrEngineParams {
            detection_model: Some(load(&detection)?),
            recognition_model: Some(load(&recognition)?),
            ..OcrEngineParams::default()
        })?;
        let mrz = build(OcrEngineParams {
            recognition_model: Some(load(&recognition)?),
            allowed_chars: Some(MRZ_CHARS.to_string()),
            ..OcrEngineParams::default()
        })?;
        Ok(Self {
            inner: Arc::new(Engines { general, mrz }),
        })
    }
}

impl Engines {
    fn read(&self, bytes: &[u8]) -> Result<String, OcrError> {
        let failed = |e: ocrs::OcrError| OcrError::Recognition(e.to_string());
        let image = imaging::load(bytes)?.into_rgb8();
        let source = ImageSource::from_bytes(image.as_raw(), image.dimensions())
            .map_err(|e| OcrError::Recognition(e.to_string()))?;
        let input = self.general.prepare_input(source).map_err(failed)?;
        let words = self.general.detect_words(&input).map_err(failed)?;
        let lines = self.general.find_text_lines(&input, &words);
        let join = |lines: Vec<Option<ocrs::TextLine>>| {
            lines
                .into_iter()
                .flatten()
                .map(|l| l.to_string())
                .collect::<Vec<_>>()
        };
        let mut text = join(
            self.general
                .recognize_text(&input, &lines)
                .map_err(failed)?,
        );
        if mrz::find_in_text(&text.join("\n")).is_none_or(|m| !m.checks.all_valid()) {
            let restricted = self.mrz.recognize_text(&input, &lines).map_err(failed)?;
            text.extend(join(restricted).into_iter().filter(|l| l.contains('<')));
        }
        Ok(text.join("\n"))
    }
}

#[async_trait]
impl OcrEngine for OcrsEngine {
    async fn recognize(&self, image: &[u8]) -> Result<String, OcrError> {
        let inner = Arc::clone(&self.inner);
        let bytes = image.to_vec();
        tokio::task::spawn_blocking(move || inner.read(&bytes))
            .await
            .map_err(|e| OcrError::Recognition(e.to_string()))?
    }

    fn name(&self) -> &'static str {
        "ocrs"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("docscan-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }

        fn files(&self) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(&self.0)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn specs(server: &MockServer) -> [ModelSpec; 2] {
        ["a.onnx", "b.onnx"].map(|file| ModelSpec {
            file,
            url: format!("{}/{file}", server.uri()),
            min_bytes: 100,
        })
    }

    async fn serve(server: &MockServer, file: &str, response: ResponseTemplate, calls: u64) {
        Mock::given(path(format!("/{file}")))
            .respond_with(response)
            .expect(calls)
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn downloads_only_missing_models_with_progress() {
        let server = MockServer::start().await;
        let body = [&[0x08u8][..], &[7; 499]].concat();
        serve(
            &server,
            "a.onnx",
            ResponseTemplate::new(200).set_body_bytes(body.clone()),
            1,
        )
        .await;
        serve(
            &server,
            "b.onnx",
            ResponseTemplate::new(200).set_body_bytes(body.clone()),
            1,
        )
        .await;
        let dir = TempDir::new("ok");
        let mut seen = Vec::new();
        for _ in 0..2 {
            ensure(&dir.0, &specs(&server), &mut |p| seen.push(p))
                .await
                .unwrap();
        }
        assert_eq!(dir.files(), ["a.onnx", "b.onnx"]);
        assert_eq!(std::fs::read(dir.0.join("a.onnx")).unwrap(), body);
        let last = seen.last().unwrap();
        assert_eq!((last.file, last.index, last.count), ("b.onnx", 1, 2));
        assert_eq!((last.downloaded, last.total), (500, Some(500)));
    }

    #[tokio::test]
    async fn failed_downloads_leave_no_files() {
        for response in [
            ResponseTemplate::new(503),
            ResponseTemplate::new(200).set_body_bytes(vec![0x08; 10]),
            ResponseTemplate::new(200).set_body_bytes(vec![b'<'; 500]),
        ] {
            let server = MockServer::start().await;
            serve(&server, "a.onnx", response, 1).await;
            let dir = TempDir::new("ko");
            let result = ensure(&dir.0, &specs(&server), &mut |_| {}).await;
            assert!(matches!(result, Err(OcrError::Download(_))), "{result:?}");
            assert!(dir.files().is_empty());
        }
    }

    #[test]
    fn load_reports_missing_and_corrupt_models() {
        let dir = TempDir::new("load");
        std::fs::create_dir_all(&dir.0).unwrap();
        assert!(matches!(
            OcrsEngine::load(&dir.0),
            Err(OcrError::ModelsMissing)
        ));
        for model in official_models() {
            std::fs::write(dir.0.join(model.file), b"non un modello").unwrap();
        }
        assert!(models_present(&dir.0));
        assert!(matches!(
            OcrsEngine::load(&dir.0),
            Err(OcrError::ModelLoad(_))
        ));
    }

    /// OCR reale. Usa i modelli in `ALLOGGIATI_OCRS_MODELS`, altrimenti li scarica (12 MB)
    /// in una directory temporanea. Il font è un monospazio di sistema o
    /// `ALLOGGIATI_TEST_FONT`.
    #[tokio::test]
    #[ignore = "richiede i modelli OCR (download) e un font di sistema"]
    async fn reads_synthetic_mrz_with_real_models() {
        use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
        use image::{DynamicImage, Rgb, RgbImage};

        let font_path = std::env::var("ALLOGGIATI_TEST_FONT")
            .ok()
            .into_iter()
            .chain(
                [
                    "C:/Windows/Fonts/consola.ttf",
                    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
                    "/System/Library/Fonts/Supplemental/Courier New.ttf",
                ]
                .map(String::from),
            );
        let font = font_path
            .filter_map(|p| std::fs::read(p).ok())
            .find_map(|bytes| FontVec::try_from_vec(bytes).ok())
            .expect("nessun font monospazio trovato");
        let scale = PxScale::from(56.0);
        let mut image = RgbImage::from_pixel(1300, 480, Rgb([245, 245, 245]));
        for (row, line) in [
            "C<ITACA00000AA4<<<<<<<<<<<<<<<",
            "6412308F2212304ITA<<<<<<<<<<<0",
            "ROSSI<<BIANCA<<<<<<<<<<<<<<<<<",
        ]
        .iter()
        .enumerate()
        {
            let mut x = 60.0;
            for c in line.chars() {
                let id = font.glyph_id(c);
                let glyph = id.with_scale_and_position(scale, point(x, 140.0 + row as f32 * 100.0));
                if let Some(outline) = font.outline_glyph(glyph) {
                    let origin = outline.px_bounds().min;
                    outline.draw(|gx, gy, coverage| {
                        let shade = (245.0 * (1.0 - coverage.min(1.0))) as u8;
                        let (px, py) = (origin.x as u32 + gx, origin.y as u32 + gy);
                        if let Some(pixel) = image.get_pixel_mut_checked(px, py) {
                            *pixel = Rgb([shade; 3]);
                        }
                    });
                }
                x += font.as_scaled(scale).h_advance(id) + 6.0;
            }
        }

        let temp = TempDir::new("real");
        let dir = std::env::var_os("ALLOGGIATI_OCRS_MODELS")
            .map_or_else(|| temp.0.clone(), PathBuf::from);
        ensure_models(&dir, |_| {}).await.unwrap();
        let engine = OcrsEngine::load(&dir).unwrap();
        // Capovolta: verifica anche il secondo tentativo.
        let png = imaging::to_png(&DynamicImage::ImageRgb8(image).rotate180()).unwrap();
        let today = jiff::civil::date(2026, 12, 29);
        let doc = crate::scan(&png, &engine, None, today).await.unwrap();
        assert_eq!(
            doc.document_number.value.as_deref(),
            Some("CA00000AA"),
            "{doc:?}"
        );
        assert_eq!(doc.birth_date.value, Some(jiff::civil::date(1964, 12, 30)));
        assert_eq!(doc.surname.value.as_deref(), Some("ROSSI"));
    }
}
