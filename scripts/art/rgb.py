"""Raw 8-bit RGB files and the sRGB transfer function, shared by the art scripts.

Python's standard library only.
"""


def read(path, w, h):
    data = open(path, "rb").read()
    assert len(data) == w * h * 3, (path, len(data))
    return data


def decode(v):
    """An 8-bit sRGB value to linear light."""
    c = v / 255.0
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def encode(l):
    """Linear light, clamped to 0-1, to the nearest 8-bit sRGB value."""
    l = min(max(l, 0.0), 1.0)
    c = l * 12.92 if l <= 0.0031308 else 1.055 * l ** (1 / 2.4) - 0.055
    return int(c * 255.0 + 0.5)
