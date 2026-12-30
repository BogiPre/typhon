from .kinds import Square


def area(side: float) -> float:
    return Square(side).area()


def volume(side: float) -> float:
    return area(side) * side


def weight(side: float) -> float:
    return volume(side) * 7.8
