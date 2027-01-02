//! Fonts given to the generator, and what they lack.

use std::num::NonZeroU32;

use img_gen::{
    Font, Generator, Icon, ImgGenRendererError, Layer, LayerOffset, Layout, Mask, PreserveAspect,
    Size, SolidColor, Typography, Weight,
};

const NOTO: &[u8] = include_bytes!("noto-sans-latin-400-normal.ttf");

fn text(content: &str, family: &str) -> Typography {
    Typography {
        content: content.into(),
        // Shrunk until all of it is drawn.
        overflow: true,
        color: SolidColor::from_string("white").unwrap().into(),
        font: Font {
            family: family.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn layout(typography: Typography) -> Layout {
    Layout {
        layers: vec![Layer {
            typography: Some(typography),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn offline() -> Generator {
    let cache = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("no-fonts-here");
    Generator::new(vec!["tests".into()], Some(cache))
        .unwrap()
        .offline()
}

fn with_noto() -> Generator {
    offline().with_fonts([NOTO.to_vec()]).unwrap()
}

#[tokio::test]
async fn given_fonts_draw_like_font_files() {
    let given = with_noto()
        .render(layout(text("Hello", "Noto Sans")))
        .await
        .unwrap();
    let mut from_file = text("Hello", "Noto Sans");
    from_file.font.path = Some("noto-sans-latin-400-normal.ttf".into());
    let from_file = offline().render(layout(from_file)).await.unwrap();
    assert!(given.data.pixels().any(|pixel| pixel.0[3] > 0));
    assert_eq!(given.data, from_file.data);
    assert!(given.missing_chars.is_empty());
}

#[tokio::test]
async fn offline_does_not_look_for_other_fonts() {
    let error = with_noto()
        .render(layout(text("Hello", "Inter")))
        .await
        .err()
        .unwrap();
    assert!(
        matches!(&error, ImgGenRendererError::FontNotGiven { family } if family == "Inter"),
        "{error:?}"
    );
    assert!(error.to_string().contains("Inter"), "{error}");
}

/// An SVG with a text in Playfair Display.
fn svg() -> Layer {
    Layer {
        icon: Some(Icon {
            image: "asset-webfont.svg".into(),
            color: None,
            preserve_aspect: PreserveAspect::On,
        }),
        ..Default::default()
    }
}

/// The first font that was given takes the place of one that an SVG names.
#[tokio::test]
async fn offline_svg_draws_with_another_font() {
    let layout = Layout {
        layers: vec![svg()],
        ..Default::default()
    };
    let given = with_noto().render(layout.clone()).await.unwrap();
    let none = offline().render(layout).await.unwrap();
    assert_ne!(given.data, none.data);
}

/// Only fonts that were given are used in place of an SVG's download, not one
/// that a text before it loaded, maybe in another weight.
#[tokio::test]
async fn svg_font_is_the_same_after_a_text() {
    let cache = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("test-font-cache");
    let generator = Generator::new(vec!["tests".into()], Some(cache)).unwrap();
    let mut bold = text("A", "Playfair Display");
    bold.font.weight = Weight::Bold;
    let outside = Layer {
        size: Some(Size {
            width: NonZeroU32::new(50),
            height: NonZeroU32::new(50),
        }),
        offset: LayerOffset { x: -100, y: 0 },
        typography: Some(bold),
        ..Default::default()
    };
    let draw = async |layers| {
        let layout = Layout {
            layers,
            ..Default::default()
        };
        generator.render(layout).await.unwrap().data
    };
    assert_eq!(draw(vec![svg()]).await, draw(vec![outside, svg()]).await);
}

/// Each of a family's files has other letters.
#[tokio::test]
async fn a_family_in_several_files() {
    let fonts = [
        &include_bytes!("roboto-greek.ttf")[..],
        &include_bytes!("roboto-greek-ext.ttf")[..],
    ]
    .map(<[u8]>::to_vec);
    let mut missing = vec![];
    for fonts in [vec![&fonts[0]], vec![&fonts[1]], vec![&fonts[0], &fonts[1]]] {
        let generator = offline().with_fonts(fonts.into_iter().cloned()).unwrap();
        let layout = layout(text("\u{3b1}\u{1f4d}", "Roboto"));
        let image = generator.render(layout).await.unwrap();
        missing.push(image.missing_chars.into_iter().collect::<String>());
    }
    assert_eq!(missing, ["\u{1f4d}", "\u{3b1}", ""]);
}

/// A file is drawn with whatever name the layout has for it.
#[tokio::test]
async fn font_file_of_another_name() {
    let draw = async |family: &str, path: &str| {
        let mut text = text("Hello", family);
        text.font.path = Some(path.into());
        offline().render(layout(text)).await
    };
    let file = "noto-sans-latin-400-normal.ttf";
    let expected = draw("Noto Sans", file).await.unwrap();
    assert_eq!(draw("Mine", file).await.unwrap().data, expected.data);

    let error = draw("Mine", "message.png").await.err().unwrap();
    assert!(error.to_string().contains("message.png"), "{error}");
    let error = draw("Mine", "typo.ttf").await.err().unwrap();
    assert!(error.to_string().contains("typo.ttf"), "{error}");
}

#[test]
fn bytes_that_are_no_font() {
    let error = offline().with_fonts([b"nothing".to_vec()]).err().unwrap();
    assert!(
        matches!(error, ImgGenRendererError::InvalidFont { .. }),
        "{error:?}"
    );
}

#[tokio::test]
async fn letters_that_no_font_has() {
    let missing = async |content: &str| {
        with_noto()
            .render(layout(text(content, "Noto Sans")))
            .await
            .unwrap()
            .missing_chars
            .into_iter()
            .collect::<String>()
    };
    assert_eq!(missing("Hi \u{43f}\u{440}\u{43f}!").await, "\u{43f}\u{440}");
    assert_eq!(missing("\u{65e5}\u{672c}").await, "\u{65e5}\u{672c}");
    // Only the part of a cluster that is missing, and nothing that is not seen.
    assert_eq!(missing("q\u{20e3}").await, "\u{20e3}");
    assert_eq!(missing("\u{2764}\u{fe0f}").await, "\u{2764}");
    assert_eq!(
        missing("\u{1f469}\u{200d}\u{1f467}").await,
        "\u{1f467}\u{1f469}"
    );
    // Chances to break a line are added to names like these.
    assert_eq!(
        missing("lsdocs_sdk.hooks.RewriteDocument(a)\nb\tc").await,
        ""
    );
}

/// A text in a mask is drawn too.
#[tokio::test]
async fn letters_missing_in_a_mask() {
    let mut layout = layout(text("Hi", "Noto Sans"));
    layout.layers[0].mask = Some(Mask {
        typography: Some(text("\u{43f}", "Noto Sans")),
        ..Default::default()
    });
    let image = with_noto().render(layout).await.unwrap();
    assert!(image.missing_chars.contains(&'\u{43f}'));
}
