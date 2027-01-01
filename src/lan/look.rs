//! How a person looks to others: an automatic icon from their key, or one they chose.

use super::{Key, hex};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::Arc;

/// Photos are this wide and high.
pub const PHOTO: u32 = 64;
const BYTES: usize = (PHOTO * PHOTO * 3) as usize;

/// A small picture as plain pixels. Nothing from another PC has to be decoded as an image file.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Photo {
    pub pixels: Arc<Vec<u8>>,
    /// Differs for each picture.
    pub id: u64,
}

impl TryFrom<Vec<u8>> for Photo {
    type Error = anyhow::Error;
    fn try_from(pixels: Vec<u8>) -> Result<Self> {
        ensure!(pixels.len() == BYTES, "not a photo");
        let hash = Sha256::digest(&pixels);
        Ok(Self {
            id: u64::from_le_bytes(hash[..8].try_into()?),
            pixels: Arc::new(pixels),
        })
    }
}

impl From<Photo> for String {
    fn from(photo: Photo) -> Self {
        hex(&photo.pixels)
    }
}

impl TryFrom<String> for Photo {
    type Error = anyhow::Error;
    fn try_from(text: String) -> Result<Self> {
        ensure!(text.len() == BYTES * 2, "not a photo");
        let digit = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
        let pair = |p: &[u8]| Some(digit(p[0])? << 4 | digit(p[1])?);
        let pixels: Option<Vec<u8>> = text.as_bytes().chunks(2).map(pair).collect();
        pixels.unwrap_or_default().try_into()
    }
}

impl Photo {
    /// The middle of a picture of your own.
    pub fn open(file: &Path) -> Result<Self> {
        let mut reader = image::ImageReader::open(file)?.with_guessed_format()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(20_000);
        limits.max_image_height = Some(20_000);
        reader.limits(limits);
        let picture = reader.decode()?;
        let small = picture.resize_to_fill(PHOTO, PHOTO, image::imageops::FilterType::Triangle);
        let on_white = |p: &image::Rgba<u8>| {
            let [r, g, b, a] = p.0.map(u32::from);
            [r, g, b].map(|c| ((c * a + 255 * (255 - a)) / 255) as u8)
        };
        let pixels: Vec<u8> = small.to_rgba8().pixels().flat_map(on_white).collect();
        pixels.try_into()
    }
}

/// What somebody chose. Anything left out is automatic.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Look {
    pub color: Option<u8>,
    /// Number of a symbol, shown in place of the initials.
    pub symbol: Option<u8>,
    pub photo: Option<Photo>,
}

impl Look {
    /// A number for the colour. The same person always gets the same one.
    pub fn color(&self, key: Key) -> usize {
        self.color.unwrap_or(key.0[0]).into()
    }
}

/// The first letters of up to two words.
pub fn initials(name: &str) -> String {
    let words: Vec<_> = name.split_whitespace().collect();
    let ends = match words[..] {
        [] => return "?".into(),
        [one] => vec![one],
        [first, .., last] => vec![first, last],
    };
    let letters = ends.iter().filter_map(|w| w.chars().next());
    letters.flat_map(char::to_uppercase).take(2).collect()
}
