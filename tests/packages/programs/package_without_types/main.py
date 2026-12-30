"""A package without types needs none: the compiler finds them, and nobody has to write any."""

import plain


def show(count: int, name: str) -> None:
    box = plain.Box(count)
    print(plain.double(count), plain.greet(name), box.size, box.grown(2).size)


show(4, "you")
print(plain.first([3, 4]), plain.first_size([plain.Box(7)]))
