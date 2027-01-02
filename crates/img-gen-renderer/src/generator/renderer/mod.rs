mod debug;
mod ellipse;
pub(super) mod fonts;
mod images;
mod mask;
mod polygon;
mod rectangle;
mod typography;
use std::{
    collections::{BTreeSet, HashSet},
    path::PathBuf,
    sync::Arc,
};

use fontsource_downloader::FontSourceClient;
use image::{ImageBuffer, Pixel, RgbaImage, imageops::overlay};
use parley::{FontContext, LayoutContext};
use resvg::{
    tiny_skia::{FillRule, Paint, Path, Pixmap, Stroke, Transform},
    usvg::fontdb,
};
use swash::scale::ScaleContext;

use crate::{
    Border, ColorKind, ImgGenRendererError, Layer, LayerOffset, LayerOrigin, Result, Size,
    validators::{HEIGHT, WIDTH},
};

pub struct Renderer<'a> {
    /// The fonts that were given, without those loaded since.
    given_fontdb: Arc<fontdb::Database>,
    svg_fontdb: Arc<fontdb::Database>,
    font_cx: FontContext,
    layout_cx: LayoutContext<typography::TextBrush>,
    scale_cx: ScaleContext,
    loaded_font_paths: HashSet<PathBuf>,
    /// Whether fonts are never downloaded.
    offline: bool,
    /// The characters drawn so far that their font families do not have.
    pub missing_chars: BTreeSet<char>,
    fontsource_client: &'a FontSourceClient,
    external_resource_paths: &'a [PathBuf],
}

impl<'a> Renderer<'a> {
    pub fn new(
        fontdb: Arc<fontdb::Database>,
        font_cx: FontContext,
        offline: bool,
        fontsource_client: &'a FontSourceClient,
        external_resource_paths: &'a [PathBuf],
    ) -> Self {
        Renderer {
            given_fontdb: fontdb.clone(),
            svg_fontdb: fontdb,
            font_cx,
            layout_cx: LayoutContext::new(),
            scale_cx: ScaleContext::new(),
            loaded_font_paths: HashSet::new(),
            offline,
            missing_chars: BTreeSet::new(),
            fontsource_client,
            external_resource_paths,
        }
    }

    /// Fill a given image buffer (`img`) with a specified `color`
    fn colorize_masked(
        color: &ColorKind,
        img: &mut ImageBuffer<image::Rgba<u8>, Vec<u8>>,
        mask: Option<&[u8]>,
        only_visible: bool,
    ) {
        let (w, _h) = (img.width(), img.height());
        for (x, y, pixel) in img.enumerate_pixels_mut() {
            let old_color = pixel.0;
            if only_visible && old_color[3] == 0 {
                continue;
            }
            let idx = (y * w + x) as usize;
            if let Some(mask) = mask {
                let mask_alpha = mask[idx];
                if mask_alpha == 0 {
                    continue;
                }
                let (r, g, b, a) = color.get_color_tuple_at(x, y);
                let final_alpha = ((mask_alpha as u16 * a as u16) / 255) as u8;
                pixel.blend(&image::Rgba([r, g, b, final_alpha]));
            } else {
                let tup = color.get_color_tuple_at(x, y);
                pixel.0 = [tup.0, tup.1, tup.2, tup.3];
            }
        }
    }

    fn colorize(
        color: &ColorKind,
        img: &mut ImageBuffer<image::Rgba<u8>, Vec<u8>>,
        only_visible: bool,
    ) {
        Self::colorize_masked(color, img, None, only_visible)
    }

    fn render_shape(
        path: Path,
        layer_color: &ColorKind,
        shape_size: ConcreteSize,
        layer_offset: &LayerOffset,
        border: &Option<Border>,
        canvas: &mut RgbaImage,
    ) -> Result<()> {
        let mut paint = Paint::default();
        paint.set_color_rgba8(255, 255, 255, 255);

        if !layer_color.is_transparent() {
            let mut pixmap = Pixmap::new(shape_size.width, shape_size.height).ok_or(
                ImgGenRendererError::PixmapAllocationFailed {
                    shape: "shape",
                    width: shape_size.width,
                    height: shape_size.height,
                },
            )?;
            pixmap.fill_path(
                &path,
                &paint,
                FillRule::EvenOdd,
                Transform::identity(),
                None,
            );
            let mut body =
                RgbaImage::from_raw(pixmap.width(), pixmap.height(), pixmap.data().to_vec())
                    .ok_or(ImgGenRendererError::RasterBufferConversionFailed {
                        shape: "shape",
                        width: pixmap.width(),
                        height: pixmap.height(),
                    })?;
            Self::colorize(layer_color, &mut body, true);
            overlay(canvas, &body, layer_offset.x.into(), layer_offset.y.into());
        }
        if let Some(b) = border
            && !b.color.is_transparent()
        {
            let stroke = Stroke {
                width: b.width.get() as f32,
                ..Default::default()
            };
            let mut pixmap = Pixmap::new(shape_size.width, shape_size.height).ok_or(
                ImgGenRendererError::PixmapAllocationFailed {
                    shape: "shape border",
                    width: shape_size.width,
                    height: shape_size.height,
                },
            )?;
            pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            let mut border =
                RgbaImage::from_raw(pixmap.width(), pixmap.height(), pixmap.data().to_vec())
                    .ok_or(ImgGenRendererError::RasterBufferConversionFailed {
                        shape: "shape border",
                        width: pixmap.width(),
                        height: pixmap.height(),
                    })?;
            Self::colorize(&b.color, &mut border, true);
            overlay(
                canvas,
                &border,
                layer_offset.x.into(),
                layer_offset.y.into(),
            );
        }
        Ok(())
    }

    pub async fn render_layer(&mut self, layer: &Layer, canvas: &mut RgbaImage) -> Result<()> {
        let layout_size = ConcreteSize::for_canvas(canvas);
        let size = ConcreteSize::for_layer(layer.size, layout_size);
        let offset = Self::resolve_layer_offset(layer, layout_size, size);
        if let Some(layer_mask) = layer.mask.as_ref() {
            let mut layer_canvas = RgbaImage::new(canvas.width(), canvas.height());
            self.render_layer_unmasked(layer, size, offset, &mut layer_canvas)
                .await?;
            self.apply_layer_mask(layer, layer_mask, offset, &mut layer_canvas)
                .await?;
            overlay(canvas, &layer_canvas, 0, 0);
            Ok(())
        } else {
            // Fast path: render directly when no mask is defined for this layer.
            self.render_layer_unmasked(layer, size, offset, canvas)
                .await
        }
    }

    pub(super) async fn render_layer_unmasked(
        &mut self,
        layer: &Layer,
        size: ConcreteSize,
        offset: LayerOffset,
        canvas: &mut RgbaImage,
    ) -> Result<()> {
        // Render layer attributes in order of priority.
        self.render_background(layer, size, offset, canvas).await?;
        self.render_rectangle(layer, size, offset, canvas)?;
        self.render_ellipse(layer, size, offset, canvas)?;
        self.render_polygon(layer, size, offset, canvas)?;
        self.render_icon(layer, size, offset, canvas).await?;
        self.render_typography(layer, size, offset, canvas).await?;
        Ok(())
    }

    pub(super) fn resolve_layer_offset(
        layer: &Layer,
        layout_size: ConcreteSize,
        layer_size: ConcreteSize,
    ) -> LayerOffset {
        let (horizontal, vertical) = match layer.origin {
            LayerOrigin::StartTop => (AxisAnchor::Start, AxisAnchor::Start),
            LayerOrigin::StartCenter => (AxisAnchor::Start, AxisAnchor::Center),
            LayerOrigin::StartBottom => (AxisAnchor::Start, AxisAnchor::End),
            LayerOrigin::CenterTop => (AxisAnchor::Center, AxisAnchor::Start),
            LayerOrigin::Center | LayerOrigin::CenterCenter => {
                (AxisAnchor::Center, AxisAnchor::Center)
            }
            LayerOrigin::CenterBottom => (AxisAnchor::Center, AxisAnchor::End),
            LayerOrigin::EndTop => (AxisAnchor::End, AxisAnchor::Start),
            LayerOrigin::EndCenter => (AxisAnchor::End, AxisAnchor::Center),
            LayerOrigin::EndBottom => (AxisAnchor::End, AxisAnchor::End),
        };
        LayerOffset {
            x: Self::axis_anchor_offset(
                layout_size.width,
                layer_size.width,
                layer.offset.x,
                horizontal,
            ),
            y: Self::axis_anchor_offset(
                layout_size.height,
                layer_size.height,
                layer.offset.y,
                vertical,
            ),
        }
    }

    fn axis_anchor_offset(layout: u32, layer: u32, offset: i32, anchor: AxisAnchor) -> i32 {
        let layout = i64::from(layout);
        let layer = i64::from(layer);
        let offset = i64::from(offset);
        let position = match anchor {
            AxisAnchor::Start => offset,
            AxisAnchor::Center => (layout - layer).div_euclid(2) + offset,
            AxisAnchor::End => layout - layer - offset,
        };
        clamp_coordinate(position)
    }

    pub(super) fn find_ext_resource_path<P: AsRef<std::path::Path>>(
        &self,
        name: P,
    ) -> Option<PathBuf> {
        for entry in self.external_resource_paths {
            if entry.is_file() && entry == name.as_ref() {
                return Some(entry.to_path_buf());
            } else {
                let path = entry.join(&name);
                if path.exists() {
                    return Some(path);
                }
            }
        }
        None
    }
}

fn clamp_coordinate(value: i64) -> i32 {
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

#[derive(Clone, Copy)]
enum AxisAnchor {
    Start,
    Center,
    End,
}

#[derive(Copy, Clone)]
pub struct ConcreteSize {
    width: u32,
    height: u32,
}

impl ConcreteSize {
    /// Resolve a layer's optional size against the layout's size, falling back
    /// to the layout dimensions when any layer dimension is `None`.
    pub(self) fn for_layer(layer_size: Option<Size>, layout_size: Self) -> Self {
        match layer_size {
            None => layout_size,
            Some(s) => Self {
                width: s.width.map_or(layout_size.width, |value| value.get()),
                height: s.height.map_or(layout_size.height, |value| value.get()),
            },
        }
    }

    pub(self) fn for_canvas(canvas: &RgbaImage) -> Self {
        Self {
            width: canvas.width().max(1),
            height: canvas.height().max(1),
        }
    }
}

impl Default for ConcreteSize {
    fn default() -> Self {
        Self {
            width: WIDTH.get(),
            height: HEIGHT.get(),
        }
    }
}

impl From<&Size> for ConcreteSize {
    fn from(value: &Size) -> Self {
        Self {
            width: value.width.unwrap_or(WIDTH).get(),
            height: value.height.unwrap_or(HEIGHT).get(),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{ConcreteSize, Renderer};
    use crate::{Layer, LayerOffset, LayerOrigin};
    use std::{collections::HashSet, path::PathBuf, sync::Arc};

    use fontsource_downloader::FontSourceClient;
    use parley::{FontContext, LayoutContext};
    use swash::scale::ScaleContext;

    #[test]
    fn find_non_existent_image() {
        let renderer = Renderer {
            external_resource_paths: &[PathBuf::from("tests")],
            given_fontdb: Default::default(),
            svg_fontdb: Arc::new(resvg::usvg::fontdb::Database::new()),
            font_cx: FontContext::default(),
            layout_cx: LayoutContext::default(),
            scale_cx: ScaleContext::default(),
            loaded_font_paths: HashSet::new(),
            offline: false,
            missing_chars: Default::default(),
            fontsource_client: &FontSourceClient::new().unwrap(),
        };
        assert!(renderer.find_ext_resource_path("nonexistent.png").is_none());
    }

    #[test]
    fn all_layer_origins_resolve_offsets() {
        let layout_size = ConcreteSize {
            width: 100,
            height: 80,
        };
        let layer_size = ConcreteSize {
            width: 20,
            height: 10,
        };
        let offset = LayerOffset { x: 3, y: -2 };
        let cases = [
            (LayerOrigin::StartTop, LayerOffset { x: 3, y: -2 }),
            (LayerOrigin::StartCenter, LayerOffset { x: 3, y: 33 }),
            (LayerOrigin::StartBottom, LayerOffset { x: 3, y: 72 }),
            (LayerOrigin::CenterTop, LayerOffset { x: 43, y: -2 }),
            (LayerOrigin::Center, LayerOffset { x: 43, y: 33 }),
            (LayerOrigin::CenterCenter, LayerOffset { x: 43, y: 33 }),
            (LayerOrigin::CenterBottom, LayerOffset { x: 43, y: 72 }),
            (LayerOrigin::EndTop, LayerOffset { x: 77, y: -2 }),
            (LayerOrigin::EndCenter, LayerOffset { x: 77, y: 33 }),
            (LayerOrigin::EndBottom, LayerOffset { x: 77, y: 72 }),
        ];

        for (origin, expected) in cases {
            let layer = Layer {
                origin,
                offset,
                ..Default::default()
            };
            assert_eq!(
                Renderer::resolve_layer_offset(&layer, layout_size, layer_size),
                expected
            );
        }
    }

    #[test]
    fn layer_origin_extreme_offsets_do_not_overflow() {
        let size = ConcreteSize {
            width: 100,
            height: 80,
        };
        let layer_size = ConcreteSize {
            width: 20,
            height: 10,
        };
        let layer = Layer {
            origin: LayerOrigin::EndBottom,
            offset: LayerOffset {
                x: i32::MIN,
                y: i32::MAX,
            },
            ..Default::default()
        };
        assert_eq!(
            Renderer::resolve_layer_offset(&layer, size, layer_size),
            LayerOffset {
                x: i32::MAX,
                y: -2147483577
            }
        );
    }
}
