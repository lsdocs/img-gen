# `img-gen-renderer`

A crate to generate images from a deterministic data structure.

See [img-gen-spec] about how to build the deterministic data structure that
this library uses.

## Example

This library simply provides a `Generator` struct and an `Image` struct (which
basically wraps around the `image::RgbaImage` struct).

```rust
use img_gen_renderer::Generator;

#[tokio::main]
async fn main() {
    // see img-gen-spec for proper example of building a Layout
    let layout = img_gen_spec::Layout{
        debug: img_gen_spec::Debug {
            enabled: true,
            ..Default::default()
        },
        ..Default::default()
    };

    // add any external images paths (file or dir) here
    let external_resource_paths = vec![];
    let cache_root = None; // using default cache dir
    let generator = Generator::new(external_resource_paths, cache_root).unwrap();

    let img = generator.render(layout).await.unwrap();

    // now do whatever you want with the image data
    let img_hash = img.get_sha256().unwrap();
    img.save(format!("{img_hash}.png").as_str()).unwrap();
}
```

## Cache-enabled

This library's `Generator` struct employs a cache to reduce repeated HTTP requests,
when downloading fonts (and their metadata), while rendering an image.

The cache location can be explicitly specified (see `Generator` API docs).

## Fonts

A text's font is a file (`font.path`), one of those given to the `Generator`, or
else a download from [Fontsource](https://fontsource.org). With `offline`, nothing
is downloaded:

```rust
use img_gen_renderer::Generator;

let noto = std::fs::read("noto-sans-latin-400-normal.ttf").unwrap();
let generator = Generator::new(vec![], None)
    .unwrap()
    .with_fonts([noto]) // layouts name it by its family, "Noto Sans"
    .unwrap()
    .offline();
```

`Image::missing_chars` has the characters that the font family of their text does
not have.

## Features

- `all-image-formats` (default): every image format of the [`image`] crate.
  Without it there are GIF, JPEG, PNG and WebP, and the executable is some 5 MB
  smaller.

[`image`]: https://crates.io/crates/image
[img-gen-spec]: https://crates.io/crates/img-gen-spec
