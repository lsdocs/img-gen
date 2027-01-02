use directories::ProjectDirs;
use fontsource_downloader::FontSourceClient;
#[cfg(feature = "pyo3")]
use pyo3::prelude::*;

use image::RgbaImage;
use parley::{
    FontContext,
    fontique::{Blob, Collection, CollectionOptions},
};
use resvg::usvg::fontdb;
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    collections::BTreeSet,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{
    ImgGenRendererError, Layout, Result,
    validators::{HEIGHT, WIDTH},
};
mod renderer;
use renderer::Renderer;

/// A class to represent an image generator.
///
/// The given `Layout` describes how to generate the `Image`.
///
/// This struct caches the font database and font source client to avoid
/// re-initializing them on every `render()` call.
#[cfg_attr(feature = "pyo3", pyclass(module = "img_gen", from_py_object))]
#[derive(Clone)]
pub struct Generator {
    /// Search paths used to resolve input images, SVG files, or font files.
    pub external_resource_paths: Vec<PathBuf>,
    fontdb: Arc<fontdb::Database>,
    font_cx: FontContext,
    offline: bool,
    fontsource_client: FontSourceClient,
    /// The root directory used for renderer cache data such as downloaded fonts.
    pub cache_root: PathBuf,
}

impl Generator {
    /// Create a new `Generator` with the given image search paths.
    ///
    /// This initializes the shared font database and font source client once.
    /// Both are cached in-memory and reused across all subsequent renders.
    pub fn new(external_resource_paths: Vec<PathBuf>, cache_root: Option<PathBuf>) -> Result<Self> {
        let fontdb = fontdb::Database::new();

        let cache_root = cache_root
            .or_else(|| {
                // Keep font downloads under img-gen's app cache by default.
                ProjectDirs::from("", "2bndy5", "img-gen")
                    .map(|dirs| dirs.cache_dir().to_path_buf())
            })
            .unwrap_or_else(|| PathBuf::from(".img-gen-cache"));

        let fontsource_client = FontSourceClient::with_cache_root(&cache_root)?;

        Ok(Generator {
            external_resource_paths,
            fontdb: Arc::new(fontdb),
            // Never the system's fonts, whichever features parley has.
            font_cx: FontContext {
                collection: Collection::new(CollectionOptions {
                    system_fonts: false,
                    ..Default::default()
                }),
                source_cache: Default::default(),
            },
            offline: false,
            fontsource_client,
            cache_root,
        })
    }

    /// Add fonts for layouts to name by their family, each the content of a font
    /// file (`ttf`, `otf`, or a collection of them).
    ///
    /// A family may be split into more than one file, each with other letters.
    /// These fonts are used in place of downloads: in a weight or style that a
    /// given family does not have, the nearest that it has is drawn. The first
    /// font also stands in for those that an SVG names and that are missing.
    pub fn with_fonts(mut self, fonts: impl IntoIterator<Item = Vec<u8>>) -> Result<Self> {
        for (index, font) in fonts.into_iter().enumerate() {
            let added = self
                .font_cx
                .collection
                .register_fonts(Blob::from(font.clone()), None);
            if added.is_empty() {
                return Err(ImgGenRendererError::InvalidFont {
                    font: format!("Given font {}", index + 1),
                });
            }
            let fontdb = Arc::make_mut(&mut self.fontdb);
            let first = fontdb.is_empty();
            fontdb.load_font_data(font);
            let family = fontdb
                .faces()
                .next()
                .and_then(|face| face.families.first())
                .map(|(name, _)| name.clone());
            if let Some(family) = family.filter(|_| first) {
                // What usvg falls back to.
                fontdb.set_serif_family(family);
            }
        }
        Ok(self)
    }

    /// Never download a font.
    ///
    /// A text whose font is neither a file nor one of
    /// [`with_fonts`](Self::with_fonts) is an error then, also that of the labels
    /// of a layout's `debug`, Roboto. The text of an SVG whose font is missing is
    /// drawn with the first font that was given, and not at all without one.
    pub fn offline(mut self) -> Self {
        self.offline = true;
        self
    }

    /// Render the `Image` described by the `Generator`'s `Layout`.
    pub async fn render(&self, layout: Layout) -> Result<Image> {
        let mut canvas = RgbaImage::new(
            layout.size.width.unwrap_or(WIDTH).get(),
            layout.size.height.unwrap_or(HEIGHT).get(),
        );

        let mut renderer = Renderer::new(
            self.fontdb.clone(),
            self.font_cx.clone(),
            self.offline,
            &self.fontsource_client,
            &self.external_resource_paths,
        );
        for layer in &layout.layers {
            renderer.render_layer(layer, &mut canvas).await?;
        }
        renderer.render_debug(&layout, &mut canvas).await?;
        Ok(Image {
            data: canvas,
            missing_chars: renderer.missing_chars,
        })
    }
}

/// A class to represent an Image object.
///
/// This class cannot be constructed from python, rather it is returned from
/// `Generator.render()`
#[cfg_attr(feature = "pyo3", pyclass(module = "img_gen", from_py_object))]
#[derive(Clone)]
pub struct Image {
    /// The raw RGBA pixel buffer for the rendered image.
    pub data: RgbaImage,
    /// The characters of the layout's texts that their font families do not have,
    /// which are not drawn as they should be. Texts inside of SVG files are not included.
    pub missing_chars: BTreeSet<char>,
}

impl Image {
    /// Save the image to a file.
    ///
    /// Does not support SVG output.
    /// The file format is inferred from the file extension in the given `name`.
    pub fn save<P: AsRef<Path>>(&self, name: P) -> Result<()> {
        let name = name.as_ref();
        self.data
            .save(name)
            .map_err(|source| ImgGenRendererError::SaveImageFailed {
                path: name.to_string_lossy().into_owned(),
                source,
            })
    }

    /// Get a byte array of the image data.
    pub fn get_bytes(&'_ self) -> Result<Cow<'_, [u8]>> {
        let bytes: Vec<u8> = self
            .data
            .bytes()
            .collect::<std::io::Result<Vec<u8>>>()
            .map_err(|source| ImgGenRendererError::CollectImageBytesFailed { source })?;
        Ok(Cow::Owned(bytes))
    }

    /// Get the SHA256 hash of the image data as a hex string.
    pub fn get_sha256(&self) -> Result<String> {
        let mut hash_gen = Sha256::new();
        hash_gen.update(self.get_bytes()?);
        let digest = hash_gen.finalize();
        Ok(digest
            .as_slice()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{Image, RgbaImage};

    #[test]
    fn hash() {
        let buffer = RgbaImage::new(50, 50);
        let img = Image {
            data: buffer,
            missing_chars: Default::default(),
        };
        let sha256 = img.get_sha256().unwrap();
        assert_eq!(
            sha256,
            "95b532cc4381affdff0d956e12520a04129ed49d37e154228368fe5621f0b9a2"
        );
    }

    /// With and without the feature `all-image-formats`.
    #[test]
    fn image_formats() {
        use image::ImageFormat;
        for format in [
            ImageFormat::Gif,
            ImageFormat::Jpeg,
            ImageFormat::Png,
            ImageFormat::WebP,
        ] {
            assert!(format.reading_enabled(), "{format:?}");
            assert!(format.writing_enabled(), "{format:?}");
        }
        assert_eq!(
            ImageFormat::Bmp.reading_enabled(),
            cfg!(feature = "all-image-formats")
        );
    }
}
