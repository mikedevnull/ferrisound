//! Card covers: fetched once, scaled down and kept in the database, so the
//! browser never has to reach Lyrion or another site for them.

use std::{fmt, io::Cursor, time::Duration};

use image::{
    DynamicImage, ImageDecoder, ImageReader, Limits, Rgb, RgbImage, codecs::jpeg::JpegEncoder,
    imageops::FilterType,
};
use sha2::{Digest, Sha256};
use url::Url;

use super::{CardId, Cards};
use crate::{
    download::{MAX_IMAGE_BYTES, read_limited},
    lyrion::{CoverId, LyrionApi, LyrionClient, LyrionClientError},
};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// Covers are scaled down to fit a square of this size.
const MAX_COVER_SIZE: u32 = 512;
const JPEG_QUALITY: u8 = 85;

/// Limits for decoding: a small file can contain a huge image.
const MAX_SOURCE_SIZE: u32 = 10_000;
const MAX_DECODED_BYTES: u64 = 128 * 1024 * 1024;

const LYRION_PREFIX: &str = "lyrion:";

/// Where a cover is fetched from. Stored as text in `card.image_url`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoverSource {
    /// Any image on the web or the local network: `http://…` or `https://…`.
    Url(Url),
    /// Lyrion artwork, `lyrion:<cover id>`. Fetched through the configured
    /// Lyrion URL, so it survives Lyrion moving to another address.
    Lyrion(CoverId),
}

impl CoverSource {
    /// `None` if it is neither a web URL nor Lyrion artwork.
    pub fn parse(s: &str) -> Option<Self> {
        if let Some(id) = s.strip_prefix(LYRION_PREFIX) {
            return CoverId::new(id).map(Self::Lyrion);
        }
        // Not just any URL: no `javascript:`, `data:`, `file:` etc.
        Url::parse(s)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https"))
            .map(Self::Url)
    }
}

impl fmt::Display for CoverSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Url(url) => url.fmt(f),
            Self::Lyrion(id) => write!(f, "{LYRION_PREFIX}{id}"),
        }
    }
}

/// A stored cover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cover {
    /// Changes whenever the image does.
    pub version: String,
    /// A JPEG file.
    pub image: Vec<u8>,
}

impl Cover {
    pub const CONTENT_TYPE: &'static str = "image/jpeg";

    pub(super) fn new(image: Vec<u8>) -> Self {
        let hash = Sha256::digest(&image);
        let version = hash[..8].iter().map(|byte| format!("{byte:02x}")).collect();
        Self { version, image }
    }
}

#[derive(Debug, thiserror::Error)]
enum CoverError {
    #[error("neither a web URL nor Lyrion artwork")]
    InvalidSource,
    #[error("download failed")]
    Http(#[from] reqwest::Error),
    #[error("download from Lyrion failed")]
    Lyrion(#[from] LyrionClientError),
    #[error("the image is too large")]
    TooLarge,
    #[error("not a supported image")]
    Image(#[from] image::ImageError),
    #[error("converting the image failed")]
    Conversion(#[from] tokio::task::JoinError),
}

/// Fetches covers and stores them with their cards.
#[derive(Debug, Clone)]
pub struct Covers {
    cards: Cards,
    lyrion: LyrionClient,
    http: reqwest::Client,
}

impl Covers {
    pub fn new(cards: Cards, lyrion: LyrionClient) -> reqwest::Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .connect_timeout(CONNECT_TIMEOUT)
            // Some image hosts reject requests without one.
            .user_agent(concat!("ferrisound/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self {
            cards,
            lyrion,
            http,
        })
    }

    /// Fetch the card's cover if it should have one but doesn't. Call this
    /// after saving a card. A failed fetch is only logged: the card then shows
    /// its placeholder.
    pub async fn fetch_for(&self, id: CardId) -> sqlx::Result<()> {
        let Some(card) = self.cards.get(id).await? else {
            return Ok(());
        };
        match card.image_url {
            Some(source) if card.cover_version.is_none() => self.fetch_and_store(id, &source).await,
            _ => Ok(()),
        }
    }

    /// Fetch all covers that are missing, one after another: those of cards
    /// from before covers were stored, and those that failed earlier.
    pub async fn fetch_missing(&self) -> sqlx::Result<()> {
        for (id, source) in self.cards.missing_covers().await? {
            self.fetch_and_store(id, &source).await?;
        }
        Ok(())
    }

    /// Lyrion artwork as it would be stored, to preview it. `None` if it can't
    /// be fetched, which is only logged.
    pub async fn preview(&self, id: CoverId) -> Option<Cover> {
        self.fetch(&CoverSource::Lyrion(id).to_string())
            .await
            .inspect_err(|error| tracing::warn!(?error, "could not fetch the artwork to preview"))
            .ok()
    }

    async fn fetch_and_store(&self, id: CardId, source: &str) -> sqlx::Result<()> {
        match self.fetch(source).await {
            Ok(cover) => {
                // Not stored if the card was deleted or changed meanwhile.
                self.cards.set_cover(id, source, &cover).await?;
            }
            Err(error) => tracing::warn!(card = %id, ?error, "could not fetch the cover"),
        }
        Ok(())
    }

    async fn fetch(&self, source: &str) -> Result<Cover, CoverError> {
        let original = match CoverSource::parse(source).ok_or(CoverError::InvalidSource)? {
            CoverSource::Lyrion(id) => self.lyrion.cover(&id).await?,
            CoverSource::Url(url) => {
                let response = self.http.get(url).send().await?.error_for_status()?;
                read_limited(response, MAX_IMAGE_BYTES)
                    .await?
                    .ok_or(CoverError::TooLarge)?
            }
        };
        // Takes long enough to hold up other requests.
        tokio::task::spawn_blocking(move || convert(&original)).await?
    }
}

/// Scale an image down to cover size and encode it as JPEG.
fn convert(original: &[u8]) -> Result<Cover, CoverError> {
    let mut reader = ImageReader::new(Cursor::new(original))
        .with_guessed_format()
        .expect("reading from memory can't fail");
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIZE);
    limits.max_image_height = Some(MAX_SOURCE_SIZE);
    limits.max_alloc = Some(MAX_DECODED_BYTES);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    if decoder.total_bytes() > MAX_DECODED_BYTES {
        return Err(CoverError::TooLarge);
    }
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    if image.width() > MAX_COVER_SIZE || image.height() > MAX_COVER_SIZE {
        image = image.resize(MAX_COVER_SIZE, MAX_COVER_SIZE, FilterType::Lanczos3);
    }
    // Photos are often stored sideways, with a note on how to turn them.
    image.apply_orientation(orientation);

    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, JPEG_QUALITY).encode_image(&on_white(image))?;
    Ok(Cover::new(jpeg))
}

/// JPEG has no transparency: put the image on a white background.
fn on_white(image: DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.into_rgb8();
    }
    let image = image.into_rgba8();
    RgbImage::from_fn(image.width(), image.height(), |x, y| {
        let [r, g, b, alpha] = image.get_pixel(x, y).0.map(u16::from);
        let blend = |channel: u16| ((channel * alpha + 255 * (255 - alpha)) / 255) as u8;
        Rgb([blend(r), blend(g), blend(b)])
    })
}

#[cfg(test)]
mod tests {
    use image::{ImageFormat, Rgba, RgbaImage};

    use super::*;

    fn encode(image: impl Into<DynamicImage>, format: ImageFormat) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        image.into().write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    }

    fn decode(cover: &Cover) -> RgbImage {
        image::load_from_memory_with_format(&cover.image, ImageFormat::Jpeg)
            .unwrap()
            .into_rgb8()
    }

    #[test]
    fn sources_round_trip() {
        for s in [
            "http://nas:8000/a.jpg?size=1",
            "https://example.com/a.jpg",
            "lyrion:1a2b3c4d",
        ] {
            assert_eq!(CoverSource::parse(s).unwrap().to_string(), s);
        }
        assert!(matches!(
            CoverSource::parse("lyrion:1a2b3c4d"),
            Some(CoverSource::Lyrion(_))
        ));
    }

    #[test]
    fn other_sources_are_rejected() {
        for s in [
            "",
            "/covers/a.jpg",
            "a.jpg",
            "http://",
            "ftp://x/a.jpg",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:image/png,",
            "lyrion:",
            "lyrion:../settings",
        ] {
            assert_eq!(CoverSource::parse(s), None, "{s}");
        }
    }

    #[test]
    fn large_images_are_scaled_down() {
        let image = RgbImage::from_pixel(1200, 600, Rgb([200, 30, 30]));
        for format in [
            ImageFormat::Png,
            ImageFormat::Jpeg,
            ImageFormat::Gif,
            ImageFormat::WebP,
        ] {
            let cover = convert(&encode(image.clone(), format)).unwrap();
            assert_eq!(decode(&cover).dimensions(), (512, 256), "{format:?}");
        }
    }

    #[test]
    fn small_images_keep_their_size() {
        let cover = convert(&encode(RgbImage::new(40, 30), ImageFormat::Png)).unwrap();
        assert_eq!(decode(&cover).dimensions(), (40, 30));
    }

    #[test]
    fn transparency_becomes_white() {
        let image = RgbaImage::from_pixel(16, 16, Rgba([0, 0, 0, 0]));
        let cover = convert(&encode(image, ImageFormat::Png)).unwrap();
        assert_eq!(decode(&cover).get_pixel(8, 8), &Rgb([255, 255, 255]));
    }

    #[test]
    fn exif_orientation_is_applied() {
        let jpeg = encode(RgbImage::new(40, 20), ImageFormat::Jpeg);
        // An APP1 segment right after the start marker: orientation 6, turn by 90°.
        let mut turned = jpeg[..2].to_vec();
        turned.extend(b"\xff\xe1\x00\x22Exif\0\0MM\0\x2a\0\0\0\x08\0\x01");
        turned.extend(b"\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0");
        turned.extend(&jpeg[2..]);

        let cover = convert(&turned).unwrap();

        assert_eq!(decode(&cover).dimensions(), (20, 40));
    }

    #[test]
    fn anything_else_is_an_error() {
        assert!(convert(b"<html>Not found</html>").is_err());
        assert!(convert(b"").is_err());
        let truncated = &encode(RgbImage::new(64, 64), ImageFormat::Png)[..60];
        assert!(convert(truncated).is_err());
        let huge = encode(RgbImage::new(MAX_SOURCE_SIZE + 1, 1), ImageFormat::Png);
        assert!(convert(&huge).is_err());
    }

    #[test]
    fn version_depends_on_the_image() {
        let version = |image: &[u8]| Cover::new(image.to_vec()).version;
        assert_eq!(version(b"a"), version(b"a"));
        assert_ne!(version(b"a"), version(b"b"));
    }
}
