# Prices for the shopping list

`peek list prices FILE` loads what the things on your list cost at different stores. The page then shows the stores under
each item, the lowest per ounce first, with a link and the day each price was seen. **Use** puts one of them on the item, so
the total beside what is left this week follows.

A price you see on a shelf can be typed under its item, on the computer or on the phone: the store, the price and, to
compare packs, the size. The newest one from each store counts, **Take off** removes it, and loading a file leaves it alone.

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
- `until` is the last day of a sale or coupon; the page leaves the price out after it. `"unconfirmed": true` marks a price that
  was not read at the store itself; it stands last. Give the price you pay, and put rewards for a later trip in `note`.
- `"ships": true` marks a price that only comes to the door. No trip counts it.
- A pack that holds several things on the list has `"items": ["Shampoo", "Conditioner"]` in place of `item`. While all of
  them are still to buy, the page shows it under the list, with what it saves or costs against the lowest prices apart.
  **Use** splits its price over its items, so the total counts it once.
- The file's prices replace the ones its items had. An empty `offers` takes them off. A mistake refuses the whole file.

## The cheapest trip

With a car, a gas price, a start and the stores nearby, the page also compares whole trips: every combination of up to 4
stores that gets the list, with the gas for the shortest loop there and back. `peek list trip FILE` loads this file:

```json
{
  "car": "Small car, automatic", "mpg": 30,
  "gas": 3.99, "gas_on": "2027-01-04", "gas_from": "average of 8 stations nearby",
  "start": [40.7128, -74.0060],
  "places": [
    { "store": "Corner Market", "at": "1 Main St", "point": [40.7228, -74.0010] },
    { "store": "Big Box", "at": "200 Mall Rd", "point": [40.7528, -73.9810] }
  ]
}
```

- Nothing is set at first, and nothing is looked up. `store` is the name the prices use. Up to 12 places; a store can have more than one.
- `start` can be the middle of a ZIP code. It stays in the data folder: the page gets distances, not the point.
- Distances are the straight line times 1.3, so they are estimates. The first 5 miles count at 20 mph and the rest at 50.
- `peek list trip --gas 4.15 --from "average of 8 stations nearby"` and `--mpg 31` change one number. Both can also be
  typed on the page, for that device. `peek list trip --off` removes the file.
- **Leave out** takes a store that closed out of the trips on that device, and **Put back** brings it back. Check the stores
  in your file first: maps keep closed ones for years.
