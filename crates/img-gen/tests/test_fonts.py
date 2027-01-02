from pathlib import Path

import pytest

from img_gen import Font, Generator, Layer, Layout, Typography

NOTO = (Path(__file__).parent / "noto-sans-latin-400-normal.ttf").read_bytes()


def layout(content: str, family: str) -> Layout:
    font = Font(family=family)
    return Layout(
        layers=[Layer(typography=Typography(content=content, font=font, overflow=True))]
    )


@pytest.mark.asyncio
async def test_given_fonts() -> None:
    generator = Generator(fonts=[NOTO], offline=True)
    image = await generator.render(layout("Hi \u043f", "Noto Sans"))
    assert image.missing_chars == ["\u043f"]
    with pytest.raises(OSError, match="Inter"):
        await generator.render(layout("Hi", "Inter"))


def test_bytes_that_are_no_font() -> None:
    with pytest.raises(OSError, match="InvalidFont"):
        Generator(fonts=[b"nothing"])
