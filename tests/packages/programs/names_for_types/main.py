"""Packages take names for types from each other, and from `typing_extensions`."""

import shop
from shop import Item, override


class Gift(shop.Base):
    @override
    def price(self) -> int:
        return 0


cup = Item("cup", 500, "used")
print(shop.total([cup, Item("pen", 120), Gift()], [1]), cup.with_name("mug"))
