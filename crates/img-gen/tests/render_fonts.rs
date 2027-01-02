//! Fonts given to the generator, and what no font has.

use img_gen::{
    Font, Generator, Icon, ImgGenRendererError, Layer, Layout, Mask, PreserveAspect, SolidColor,
    Typography,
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

/// The fonts that an SVG names are a wish: others take their place.
#[tokio::test]
async fn offline_svg_draws_without_its_fonts() {
    let layout = Layout {
        layers: vec![Layer {
            icon: Some(Icon {
                image: "asset-webfont.svg".into(),
                color: None,
                preserve_aspect: PreserveAspect::On,
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    with_noto().render(layout).await.unwrap();
}

#[test]
fn bytes_that_are_no_font() {
    let error = offline().with_fonts([b"nothing".to_vec()]).err().unwrap();
    assert!(
        matches!(error, ImgGenRendererError::InvalidFont),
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
