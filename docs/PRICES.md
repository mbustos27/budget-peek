# Prices for the shopping list

`peek list prices FILE` loads what the things on your list cost at different stores. The page then shows the stores under
each item, the lowest per ounce first, with a link and the day each price was seen. **Use** puts one of them on the item, so
the total beside what is left this week follows.

This program asks no store for prices. The file comes from you, or from a tool of yours that looks them up:

```json
[
  {
    "item": "Dish soap",
    "offers": [
      { "store": "Corner Market", "title": "Dish soap, 18 fl oz", "cents": 449, "size": 18, "unit": "fl oz",
        "url": "https://shop.example/soap", "note": "with the store's card", "on": "2027-01-04" }
    ]
  }
]
```

- `item` is a name on the list, or a part of it that no other item has.
- `size` is everything in the pack, so two bottles of 13.5 fl oz are 27. Leave out `size` and `unit` when they are not known.
- `on` is the day the price was seen. `title`, `url` and `note` are optional.
- The file's prices replace the ones its items had. An empty `offers` takes them off. A mistake refuses the whole file.
