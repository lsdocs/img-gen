/// Layer attribute validators and helper types used by the public specification model.
pub mod layers;
pub use layers::{
    Arc, Background, Border, ColorGradient, ColorKind, ConicalGradient, Corners, Ellipse, Font,
    HEIGHT, Icon, IrregularPolygonSides, LayerOffset, LayerOrigin, Line, LineHeight,
    LinearGradient, Polygon, PolygonSides, PreserveAspect, Presets, RadialGradient, Rectangle,
    RegularPolygonSides, Size, SolidColor, Spread, TRANSPARENT, Typography, TypographyAlign, WIDTH,
    Weight,
};

mod layout;
pub use layout::{Debug, Layer, Layout, Mask};
