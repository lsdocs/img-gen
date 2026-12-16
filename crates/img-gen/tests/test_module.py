import img_gen

# The classes the `img_gen` module exports, by their Python names.
CLASSES = [
    "Arc",
    "Background",
    "Border",
    "ColorGradient",
    "ColorKind",
    "ConicalGradient",
    "Corners",
    "Debug",
    "Ellipse",
    "Font",
    "Generator",
    "Icon",
    "Image",
    "IrregularPolygonSides",
    "Layer",
    "Offset",
    "LayerOrigin",
    "Layout",
    "Line",
    "LinearGradient",
    "Mask",
    "Polygon",
    "PolygonSides",
    "PreserveAspect",
    "Presets",
    "RadialGradient",
    "Rectangle",
    "RegularPolygonSides",
    "Size",
    "SolidColor",
    "Spread",
    "Typography",
    "TypographyAlign",
    "Weight",
]


def test_module_exports():
    for name in CLASSES:
        cls = getattr(img_gen, name)
        assert cls.__module__ == "img_gen", name


def test_layer_origin_constructor():
    layer = img_gen.Layer(origin=img_gen.LayerOrigin.EndBottom)
    assert layer.origin == img_gen.LayerOrigin.EndBottom
