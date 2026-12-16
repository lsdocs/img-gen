use std::num::NonZeroU32;

use img_gen::{
    Debug, Generator, Layer, LayerOffset, LayerOrigin, Layout, Size, Typography, TypographyAlign,
};

#[tokio::test]
async fn render() {
    let layout = Layout {
        size: Size {
            width: NonZeroU32::new(300),
            height: NonZeroU32::new(300),
        },
        layers: vec![Layer {
            size: Some(Size {
                width: NonZeroU32::new(250),
                height: NonZeroU32::new(250),
            }),
            offset: LayerOffset { x: 25, y: 25 },
            ..Default::default()
        }],
        debug: Some(Debug {
            enable: true,
            grid: true,
            grid_step: 25,
            ..Default::default()
        }),
    };
    let generator = Generator::new(vec![], None).unwrap();
    let img = generator.render(layout).await.unwrap();
    img.save("tests/out/test_debug.png").unwrap();
}

#[tokio::test]
async fn off_canvas_origin_does_not_overflow_debug_or_typography() {
    let layout = Layout {
        size: Size {
            width: NonZeroU32::new(100),
            height: NonZeroU32::new(80),
        },
        layers: vec![Layer {
            size: Some(Size {
                width: NonZeroU32::new(20),
                height: NonZeroU32::new(10),
            }),
            origin: LayerOrigin::CenterCenter,
            offset: LayerOffset {
                x: i32::MAX - 40,
                y: i32::MAX - 35,
            },
            typography: Some(Typography {
                align: TypographyAlign::EndBottom,
                ..Default::default()
            }),
            ..Default::default()
        }],
        debug: Some(Debug {
            enable: true,
            ..Default::default()
        }),
    };
    let generator = Generator::new(vec![], None).unwrap();
    generator.render(layout).await.unwrap();
}
