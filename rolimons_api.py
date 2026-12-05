import json
import random
from handler.handle_logs import log
from handler.handle_requests import RequestsHandler
from handler.handle_json import JsonHandler
from handler.handle_config import ConfigHandler
from handler.exceptions_types import (
    TradebotError,
    RolimonsError,
    NoItemsToScan,
)

import roblox_api
import time

# Items are re-scanned when their saved sales data is older than this
RESCAN_AFTER_SECONDS = 2 * 86400


def price_far_from_rap(item: dict, limit) -> bool:
    """
    [Projected] Min Price Difference: a RAP item (no Rolimons value) whose
    lowest price is at least this far from its RAP, above or below. Between
    -1 and 1 = a share of RAP (0.3 = 30%), otherwise Robux. None = off.
    Items nobody is selling (no lowest price) can't be compared.
    """
    if not isinstance(limit, (int, float)) or isinstance(limit, bool) or not limit:
        return False
    if item.get("rolimons_value", item.get("value")):
        return False
    price, rap = item.get("best_price"), item.get("rap")
    if not price or price <= 0 or not rap or rap <= 0:
        return False
    difference, limit = abs(price - rap), abs(limit)
    return difference / rap >= limit if limit < 1 else difference >= limit


def rap_spiked(item: dict, entry: dict | None, limit) -> bool:
    """
    [Projected] Valued RAP Spike: a valued item whose RAP is at least this
    far above its typical price (the middle daily price of the last 90 days,
    saved by the scan). Between 0 and 1 = a share of RAP (0.5 = 50%),
    otherwise Robux. None = off. Uses today's RAP, so a spike counts before
    the item is scanned again.
    """
    if not isinstance(limit, (int, float)) or isinstance(limit, bool) or not limit:
        return False
    if not item.get("rolimons_value", item.get("value")):
        return False
    typical, rap = (entry or {}).get("typical_price"), item.get("rap")
    if not typical or not rap or rap <= 0:
        return False
    difference, limit = rap - typical, abs(limit)
    return difference / rap >= limit if limit < 1 else difference >= limit


class Item:
    def __init__(
        self,
        item_id,
        item_name,
        asset_type,
        original_price,
        created,
        first_timestamp,
        best_price,
        favorited,
        num_sellers,
        rap,
        owners,
        bc_owners,
        copies,
        deleted_copies,
        bc_copies,
        hoarded_copies,
        acronym,
        value,
        demand,
        trend,
        projected,
        hyped,
        rare,
        total_value,
        thumbnail_url_lg,
        category_id,
        original_asset_id,
    ):
        self.item_id = item_id
        self.item_name = item_name
        self.asset_type = asset_type
        self.original_price = original_price
        self.created = created
        self.first_timestamp = first_timestamp
        self.best_price = best_price
        self.favorited = favorited
        self.num_sellers = num_sellers
        self.rap = rap
        self.owners = owners
        self.bc_owners = bc_owners
        self.copies = copies
        self.deleted_copies = deleted_copies
        self.bc_copies = bc_copies
        self.hoarded_copies = hoarded_copies
        self.acronym = acronym
        # self.valuation_method = valuation_method
        self.value = value
        self.demand = demand
        self.trend = trend
        self.projected = projected
        self.hyped = hyped
        self.rare = rare
        self.total_value = total_value
        self.thumbnail_url_lg = thumbnail_url_lg
        self.category_id = category_id
        self.original_asset_id = original_asset_id

    def __repr__(self):
        return self.to_dict()

    def to_dict(self):
        return {
            "item_id": self.item_id,
            "item_name": self.item_name,
            "asset_type": self.asset_type,
            "original_price": self.original_price,
            "created": self.created,
            "first_timestamp": self.first_timestamp,
            "best_price": self.best_price,
            "favorited": self.favorited,
            "num_sellers": self.num_sellers,
            "rap": self.rap,
            "owners": self.owners,
            "bc_owners": self.bc_owners,
            "copies": self.copies,
            "deleted_copies": self.deleted_copies,
            "bc_copies": self.bc_copies,
            "hoarded_copies": self.hoarded_copies,
            "acronym": self.acronym,
            # 'valuation_method': self.valuation_method,
            "value": self.value,
            "demand": self.demand,
            "trend": self.trend,
            "projected": self.projected,
            "hyped": self.hyped,
            "rare": self.rare,
            "total_value": self.total_value,
            "thumbnail_url_lg": self.thumbnail_url_lg,
            "category_id": self.category_id,
            "original_asset_id": self.original_asset_id,
        }


class RolimonAPI:
    # make it so its only one instance
    _instance = None

    def __new__(cls, *args, **kwargs):
        if cls._instance is None:
            cls._instance = super(RolimonAPI, cls).__new__(cls)
            cls._instance.__initialized = False
        return cls._instance

    def __init__(self, cookie: dict = None):
        if self.__initialized:
            return
        self.__initialized = True  # Avoid reinitialization
        self.item_data = {}
        self.rolimon_account = RequestsHandler(use_proxies=False, cookie=cookie)
        self.rolimon_parser = RequestsHandler()
        self.projected_json = JsonHandler("projected_checker.json")
        self.config = ConfigHandler("config.cfg")
        try:
            self.update_data()
        except RolimonsError as e:
            log(
                f"[ROLIMONS] Couldn't load Rolimons data at startup, will retry: {e}",
                severityNum=3,
            )
        # ItemID: Timestamp
        self.scanned_items_for_owners = {}
        # print(self.config.filter_users)

    def return_item_to_scan(self, skip=(), weight=None) -> Item:
        """
        A random item to find owners of.
        skip: ids of items whose owners were all read already.
        weight(item id): how much more likely the item is picked ([Trade
        Partners] Learn Items: items whose owners accept more often).
        """
        minimum_value = self.config.scan_items["Minimum_Value_of_Item"]
        minimum_rap = self.config.scan_items["Minimum_Rap_of_Item"]
        minimum_owners = self.config.scan_items["Minimum_Owners_of_Item"]
        minimum_demand = self.config.scan_items["Minimum_Demand_of_Item"]
        minimum_trend = self.config.scan_items["Minimum_Trend_of_Item"]
        scan_type = self.config.scan_items["Scan_Type"]
        scan_rares = self.config.scan_items["Scan_Rares"]

        if not self.item_data:
            # Raises RolimonsError if it still can't load
            self.update_data()
        # for item in self.item_data.values():
        #   print(item['item_name'], item['trend'])
        filtered_items = [
            item
            for item in self.item_data.values()
            if (
                (scan_type.lower() == "rap" and not item["value"])
                or (scan_type.lower() == "value" and item["value"])
                or (
                    scan_type.lower() == "both"
                    and (
                        (scan_rares and item["rare"])
                        or (not scan_rares and not item["rare"])
                    )
                )
            )
            and (
                (item["value"] is None or item["value"] >= minimum_value)
                and (item["rap"] is None or item["rap"] >= minimum_rap)
                and (item["owners"] is None or item["owners"] >= minimum_owners)
                and (item["demand"] is None or item["demand"] >= minimum_demand)
                and (item["trend"] is None or item["trend"] >= minimum_trend)
            )
        ]

        def unread(items):
            return [i for i in items if str(i.get("original_asset_id")) not in skip]

        filtered_items = unread(filtered_items)

        if self.config.debug["show_scanning_users"]:
            log(f"[OWNERS] Picking a random item out of {len(filtered_items)}", dontPrint=True)

        if not filtered_items:
            if skip:
                raise NoItemsToScan(
                    "Every owner of every item that matches your filters was read "
                    "already. They're read again after Remember Scanned Owners Days, "
                    "or loosen the [Scan Items] filters"
                )
            raise NoItemsToScan(
                f"No items match the [Scan Items] filters (scan type {scan_type}); loosen them in config.cfg"
            )

        # TODO: add into table with timestamp and if we get the same item check if the time has been 30 minutes and if it has remove and return it
        if weight is not None:
            return random.choices(
                filtered_items,
                weights=[weight(item.get("item_id")) for item in filtered_items],
            )[0]
        return random.choice(filtered_items)
        # print(filtered_items)

    def add_data_to_inventory(self, inventory, is_self=False, allow_slow=False) -> dict:
        """
        Returns inventory with rolimon data appended into it
        also scans for projecteds

        basically post processing of the inventory after getting it from roblox API
        """

        filtered_inventory = {}

        def need_to_scan(asset_id):
            """
            Checks if item is already cached as projected then checks if its projected.
            if its not in cache we check if its projected then save it

            """

            def is_recently_scanned(projected_data, asset_id):
                """Scanned in the last 2 days."""
                timestamp = projected_data[str(asset_id)].get("timestamp")
                if timestamp is None:
                    return False
                return time.time() - timestamp <= RESCAN_AFTER_SECONDS

            def big_price_change(assetid, project_data, threshold=0.5):
                """
                The threshold is set to 1.0 (100%), which represents a "double" in price.
                If the percentage change is 1.0 (100%), the price has doubled.
                If the percentage change is greater than 1.0, the price has more than doubled.
                If the percentage change is less than 1.0, the price has not doubled yet.

                For example:
                A price change from 200 to 400 has a 100% increase, or 1.0 (doubling).
                A price change from 100 to 150 has a 50% increase, or 0.5 (not double).
                A price change from 100 to 200 has a 100% increase, or 1.0 (doubling).
                """

                last_price = projected_data[str(asset_id)].get("last_price")
                current_price = self.item_data[asset_id]["best_price"]

                # No price on either side (no sellers), can't compare
                if not last_price or current_price is None:
                    return False

                difference = abs(current_price - last_price)
                return difference / last_price >= threshold

            projected_data = self.projected_json.read_cached()
            projected_ids = projected_data.keys()

            if str(asset_id) in projected_ids:
                recently_scanned = is_recently_scanned(projected_data, asset_id)
                price_change = big_price_change(asset_id, projected_data)
                # Scanned before typical prices were saved: Valued RAP Spike needs one
                item = self.item_data[asset_id]
                if (
                    valued_rap_spike
                    and item.get("rolimons_value", item.get("value"))
                    and "typical_price" not in projected_data[str(asset_id)]
                ):
                    return True

                # print(f"recently scanned: {recently_scanned} (should be true) big price change (should be false): {price_change}")

                # Scan if not recently scanned or if there's a big price change
                # print("recently scanned:", recently_scanned, "big price change:", price_change)
                if not recently_scanned or price_change:
                    return True
                else:
                    return False
            else:
                # print("item not in projected data")
                return True

                # Commented out so value items can have rap algo value
                # Skip scanning if the item is valued
                # return self.item_data[str(asset_id)]['rap'] != self.item_data[str(asset_id)]['value']

        minimum_daily_sales = self.config.filter_items["MinDailySales"]
        max_sales_gap = self.config.filter_items["MaxSalesGap"]
        rap_algo_for_valued = self.config.trading["Rap_Algo_For_Valued"]
        check_valued = self.config.projected_detection.get("Check_Valued_Items", False)
        min_price_difference = self.config.projected_detection.get("MinPriceDifference")
        valued_rap_spike = self.config.projected_detection.get("ValuedRAPSpike")
        for item in inventory:
            asset_id = inventory[item]["item_id"]
            if asset_id not in self.item_data:
                log(f"{asset_id} not on Rolimons yet, leaving it out", dontPrint=True)
                continue
            # total value reutns the RAP if theres no value
            rap = self.item_data[asset_id]["rap"]

            # Make rap independent from value
            value = self.item_data[asset_id]["value"]
            if value == rap or value is None:
                value = 0

            demand = self.item_data[asset_id]["demand"]
            # item_price = self.item_data[asset_id]["best_price"]
            total_value = self.item_data[asset_id]["total_value"]

            is_projected = False

            rap_algo_value = None
            item_volume = None
            sale_gap = None

            if need_to_scan(asset_id):
                try:
                    roblox_api.RobloxAPI().is_projected_api(
                        item_id=asset_id,
                        collectibleId=inventory[item]["collectibleItemId"],
                    )
                except TradebotError as e:
                    log(f"[ITEMS] Projected check failed for {asset_id}: {e}", severityNum=2)

            projected_data = self.projected_json.read_cached()

            projected_entry = projected_data.get(asset_id)
            if projected_entry is not None:
                try:
                    is_projected = projected_entry["is_projected"]
                    rap_algo_value = projected_entry["value"]
                    item_volume = projected_entry["volume"]
                    sale_gap = projected_entry["average_gap"]
                except (KeyError, TypeError) as e:
                    log(
                        f"[ITEMS] Sales data for {asset_id} is incomplete ({e}), skipping the item"
                    )
                    continue

            # Applied after the scan data so the setting isn't overwritten by
            # the scanned algorithm value
            if value != 0:
                mode = (rap_algo_for_valued or "rap_algo").lower()
                if mode == "rolimon_value":
                    rap_algo_value = value
                elif mode == "zero_value":
                    rap_algo_value = 0
                elif mode != "rap_algo":
                    log(
                        "[CONFIG] Algorithm For Valued Items isn't set right, using rap_algo"
                    )

            # [Projected] Check Valued Items off: valued items never count
            if is_projected and value != 0 and not check_valued:
                is_projected = False
            # Lowest price far from RAP (RAP items only)
            if not is_projected and price_far_from_rap(
                self.item_data[asset_id], min_price_difference
            ):
                is_projected = True
            # RAP pushed far above its usual price (valued items only)
            if not is_projected and rap_spiked(
                self.item_data[asset_id], projected_entry, valued_rap_spike
            ):
                is_projected = True

            if not is_self:
                # Sales checks only apply to RAP items (value 0); None = no limit
                too_few_sales = (
                    isinstance(minimum_daily_sales, (int, float))
                    and float(item_volume or 0) < minimum_daily_sales
                )
                too_slow = (
                    isinstance(max_sales_gap, (int, float))
                    and sale_gap is not None
                    and float(sale_gap) > max_sales_gap
                )
                slow_seller = value == 0 and (too_few_sales or too_slow)
                if is_projected or item_volume is None or slow_seller and not allow_slow:
                    continue
            else:
                slow_seller = False

            filtered_inventory[item] = {
                "item_id": asset_id,
                "value": value,
                "rap": rap,
                "demand": demand,
                "rap_algorithm": rap_algo_value,
                "total_value": total_value,
                "item_volume": item_volume,
                # Only ours can be (theirs are skipped above), for
                # [Projected] Prioritize Sending Projecteds
                "projected": bool(is_projected),
                # [Items] Allow Slow Sellers: a RAP item below the sales limits,
                # only taken in trades that win RAP Algorithm
                "slow_seller": slow_seller,
            }

        # apply more usefull info about the item
        return filtered_inventory

    def update_data(self) -> None:
        """
        scrapes rolimons.com/catalog item_details because the API doesn't show shit like owners
        Keeps the old data and raises RolimonsError if the page can't be loaded or parsed.
        """
        try:
            page = self.rolimon_parser.requestAPI("https://www.rolimons.com/catalog")
        except TradebotError as e:
            raise RolimonsError(f"Couldn't reach rolimons catalog: {e}") from e

        try:
            raw = page.text.split("var item_details = ")[1].split(";")[0]
            item_details = json.loads(raw)
        except (IndexError, ValueError) as e:
            raise RolimonsError(
                f"Rolimons catalog page format changed, couldn't find item_details: {e}"
            ) from e

        new_data = {}
        for item_id, item_info in item_details.items():
            try:
                new_data[item_id] = Item(item_id, *item_info).to_dict()
            except TypeError as e:
                raise RolimonsError(
                    f"Rolimons item format changed ({len(item_info)} fields for {item_id}): {e}"
                ) from e

        if not new_data:
            raise RolimonsError("Rolimons catalog returned no items")
        # Swap in one step so other threads never see half-loaded data
        self.item_data = new_data

    def return_trade_ads(self):
        """
        Returns rolimons recent trade ads
        """
        try:
            get_ads_response = self.rolimon_parser.requestAPI(
                "https://api.rolimons.com/tradeads/v1/getrecentads"
            )
            response = get_ads_response.json()
        except (TradebotError, ValueError) as e:
            raise RolimonsError(f"Couldn't get trade ads: {e}") from e
        if not response.get("success"):
            return False

        return response.get("trade_ads", [])
        # 6 downgrade
        # 1 demand
        # 5 upgrade
        # 10 adds

    # Check config to see if we need to filter this user

    def activity_algorithm(self, userid):
        pass

    def validate_user(self, userid):
        # If can trade
        # Last Online
        # Last Traded
        # Min total value and items
        # Rolimon verified badge
        # Have an algorithm to check how much a person trades (take into fact their graph and how many of their items is owned since)
        pass
