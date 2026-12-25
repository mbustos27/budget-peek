"""Makes assets/stores.tsv, the store list `peek spend guess` reads: python tools/stores.py nsi.min.json

The input is dist/json/nsi.min.json of the npm package name-suggestion-index (BSD-3-Clause, see THIRD-PARTY.md).
Each line is: the name in lower case without spaces or marks, the name to show, and the kinds of store it can be.
"""
import json, pathlib, sys, unicodedata

KINDS = {
    "groceries": "shop/supermarket shop/greengrocer shop/butcher shop/frozen_food shop/dairy shop/deli shop/spices",
    "eating": "amenity/fast_food amenity/restaurant amenity/pub amenity/bar",
    "coffee": "amenity/cafe shop/coffee shop/tea",
    "snacks": "amenity/ice_cream shop/bakery shop/pastry shop/confectionery shop/chocolate shop/beverages",
    "fuel": "amenity/fuel",
    "charging": "amenity/charging_station",
    "convenience": "shop/convenience",
    "car": "shop/car_repair shop/car_parts shop/tyres amenity/car_wash",
    "health": "amenity/pharmacy shop/chemist shop/optician amenity/dentist amenity/clinic amenity/doctors amenity/hospital "
              "healthcare/laboratory healthcare/physiotherapist healthcare/counselling shop/hearing_aids shop/medical_supply shop/nutrition_supplements",
    "fitness": "leisure/fitness_centre leisure/sports_centre leisure/dance",
    "beauty": "shop/cosmetics shop/beauty shop/hairdresser shop/perfumery shop/massage",
    "clothes": "shop/clothes shop/shoes shop/jewelry shop/watches shop/fashion_accessories shop/bag",
    "home": "shop/furniture shop/houseware shop/doityourself shop/hardware shop/paint shop/bed shop/kitchen shop/interior_decoration shop/appliance shop/garden_centre",
    "electronics": "shop/electronics shop/computer shop/camera shop/hifi",
    "shopping": "shop/sports shop/outdoor shop/toys shop/books shop/gift shop/craft shop/stationery shop/games shop/video_games shop/music shop/party shop/charity shop/second_hand shop/baby_goods",
    "general": "shop/department_store shop/variety_store shop/wholesale shop/country_store",
    "fun": "amenity/cinema tourism/theme_park leisure/bowling_alley leisure/amusement_arcade leisure/trampoline_park leisure/miniature_golf leisure/escape_game leisure/indoor_play",
    "travel": "tourism/hotel tourism/motel tourism/hostel amenity/car_rental shop/travel_agency",
    "pets": "shop/pet amenity/veterinary amenity/animal_boarding",
    "phone": "shop/mobile_phone shop/telecommunication",
}
# Bank names and online services the list does not have. Only names known across the country belong here.
MORE = """walmart|Walmart|general,groceries;wmsupercenter|Walmart|general,groceries;amazon|Amazon|general;amznmktp|Amazon|general;amazonprime|Amazon Prime|streaming;primevideo|Prime Video|streaming;7eleven|7-Eleven|convenience
target|Target|general,groceries;costco|Costco|general,groceries;costcowhse|Costco|general,groceries;costcogas|Costco Gas|fuel;samsclub|Sam's Club|general,groceries
innout|In-N-Out|eating;innoutburger|In-N-Out|eating;smartandfinal|Smart & Final|groceries;chickfila|Chick-fil-A|eating;doordash|DoorDash|eating;grubhub|Grubhub|eating;ubereats|Uber Eats|eating
netflix|Netflix|streaming;spotify|Spotify|streaming;spotifyusa|Spotify|streaming;hulu|Hulu|streaming;disneyplus|Disney+|streaming;youtubepremium|YouTube Premium|streaming
steampurchase|Steam|games;playstationnetwork|PlayStation|games;nintendo|Nintendo|games;ubertrip|Uber|rides;lyft|Lyft|rides;usps|USPS|post;applebill|Apple|streaming;googleyoutube|YouTube|streaming;googleyoutubepremium|YouTube Premium|streaming;googleyoutubepremi|YouTube Premium|streaming;googlegoogleone|Google One|streaming;discordnitromonthly|Discord|streaming;grammarly|Grammarly|streaming;grammarlyco|Grammarly|streaming;googleone|Google One|streaming;hbomax|HBO Max|streaming;paramountplus|Paramount+|streaming;peacock|Peacock|streaming;peacocktv|Peacock|streaming;crunchyroll|Crunchyroll|streaming;audible|Audible|streaming;kindleunltd|Kindle Unlimited|streaming;adobe|Adobe|streaming;dropbox|Dropbox|streaming;patreon|Patreon|streaming;patreonmembership|Patreon|streaming;openai|OpenAI|streaming;openaichatgptsubscr|ChatGPT|streaming;claudeaisubscription|Claude|streaming;canva|Canva|streaming;walmartmember|Walmart+|streaming
instacart|Instacart|groceries;postmates|Postmates|eating;ddoordash|DoorDash|eating;uber|Uber|rides;uber1eats|Uber Eats|eating;uberone|Uber One|rides;kindlesvcs|Kindle|shopping;ebay|eBay|shopping;etsy|Etsy|shopping;temu|Temu|shopping;aliexpress|AliExpress|shopping;tiktokshop|TikTok Shop|shopping;shein|Shein|clothes;rossstores|Ross|general;gapoutlet|Gap Outlet|clothes;quickquack|Quick Quack Car Wash|car;homedepot|The Home Depot|home;cvs|CVS Pharmacy|health
attbill|AT&T|phone;attpayment|AT&T|phone;verizonwireless|Verizon|phone;vzwrlss|Verizon|phone;tmobilepostpaid|T-Mobile|phone;mintmobile|Mint Mobile|phone;comcast|Xfinity|internet;comcastxfinity|Xfinity|internet;xfinity|Xfinity|internet;spectrum|Spectrum|internet
southwes|Southwest|travel;southwestair|Southwest|travel;deltaair|Delta|travel;deltaairlines|Delta|travel;unitedairlines|United|travel;americanair|American Airlines|travel;jetblue|JetBlue|travel;airbnb|Airbnb|travel;expedia|Expedia|travel;ticketmaster|Ticketmaster|fun;fandango|Fandango|fun;roblox|Roblox|games;steamgames|Steam|games;playstation|PlayStation|games;microsoftxbox|Xbox|games"""


def key(name):
    plain = unicodedata.normalize("NFKD", name.replace("&", " and ")).lower()
    return "".join(c for c in plain if c.isascii() and c.isalnum())


def here(where):
    low = lambda k: [str(x).lower() for x in where.get(k, [])]
    inside = low("include") or ["001"]
    return "us" not in low("exclude") and any(x in ("001", "us") or x.startswith("us-") for x in inside)


def main(path):
    data = json.loads(pathlib.Path(path).read_text(encoding="utf-8"))["nsi"]
    out = {}
    for kind, tags in KINDS.items():
        for tag in tags.split():
            for item in data.get(f"brands/{tag}", {}).get("items", []):
                shown = " ".join(item["displayName"].split("(")[0].split())
                if not here(item["locationSet"]) or not shown.isprintable():
                    continue
                for name in {shown, item["tags"].get("brand", shown), item["tags"].get("name", shown), *item.get("matchNames", [])}:
                    k = key(name)
                    if len(k) >= 3 and not k.isdigit():
                        out.setdefault(k, (shown, set()))[1].add(kind)
    for row in MORE.replace("\n", ";").split(";"):
        k, shown, kinds = row.split("|")
        out[k] = (shown, set(kinds.split(",")))
    text = "".join(f"{k}\t{shown}\t{','.join(sorted(kinds))}\n" for k, (shown, kinds) in sorted(out.items()))
    pathlib.Path(__file__).parent.parent.joinpath("assets/stores.tsv").write_text(text, encoding="utf-8", newline="\n")
    print(len(out), "names,", len(text.encode()), "bytes")


main(sys.argv[1])
