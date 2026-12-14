from spython import square, red, Color, Image


def make() -> Image:
    return square(50.0, red)


def tint() -> Color:
    return Color(1, 2, 3, "x")
