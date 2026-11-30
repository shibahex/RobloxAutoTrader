"""
--sample-trades ACCOUNT_ID TRADER_ID...: the trades the bot would make right
now with config.cfg, for the web page's config tester. Sends nothing.

Loads the account like the trader does, loads each trader's inventory, and
runs the same TradeMaker. Prints one line "SAMPLE_TRADES {json}" at the end:
{"results": [{"trader", "give": [item ids], "get": [item ids], "robux"} or
{"trader", "none": why no trade passed, "advice": [plain reasons]} or
{"trader", "error"}]}. Each also has both inventories ("mine_all"/
"theirs_all", one id per copy), the copies your rules keep ("mine_ok"/
"theirs_ok") and why each other copy was left out ("mine_why"/"theirs_why",
lined up with the "_all" lists, null = kept).

Trader id 0 is a made-up trader holding Rolimons items near your items'
worth (no real person, no Roblox calls for them): MARKET_TRADERS of them.
"""

import json
import random
import time

from handler import exceptions_types
from handler.handle_config import on_item_list
from handler.handle_json import JsonHandler
from handler.handle_logs import log
from rolimons_api import RESCAN_AFTER_SECONDS, price_far_from_rap, rap_spiked
from trade_algorithm import failed_stats, failed_text, gain_bounds

# A test shouldn't take the full Max Seconds Per Trader
MAX_SECONDS = 30
# Trader id 0: a made-up trader holding Rolimons items (market_inventory)
MARKET = 0
# Made-up traders tried, and items each one holds
MARKET_TRADERS = 3
MARKET_ITEMS = 40

DEMAND = {-1: "no demand", 0: "Terrible", 1: "Low", 2: "Normal", 3: "High", 4: "Amazing"}


def money(n) -> str:
    return f"{n:,.0f}"


def item_name(account, item_id) -> str:
    data = account.rolimon.item_data.get(item_id) or {}
    return data.get("item_name") or item_id


def inventory_with_reasons(account, user_id, kept_ids) -> tuple[list, list]:
    """
    Every tradeable copy a user has ("1:123"), and for each why your item
    rules leave it out (None = kept), in the same order. Uses the inventory
    pages already loaded. Mirrors RobloxAPI.fetch_inventory and
    add_data_to_inventory, only to explain them: what's kept comes from
    kept_ids, the real result.
    """
    config = account.config
    filters = config.filter_items
    is_self = str(user_id) == str(account.account_id)
    passes = "Passes your rules, but the bot left it out (it may have changed since it loaded)"
    projected = account.rolimon.projected_json.read_cached()
    left = {}
    for item_id in kept_ids:
        left[item_id] = left.get(item_id, 0) + 1
    seen = {}
    ids, reasons = [], []

    def why(item_id, instance) -> str:
        data = account.rolimon.item_data.get(item_id)
        if data is None:
            return "Not on Rolimons yet"
        if instance is None:
            return "Roblox didn't send this copy"
        if instance.get("isOnHold"):
            return "On hold (just bought or traded), Roblox won't trade it yet"
        # Copies counted like fetch_inventory: on-hold ones don't count
        seen[item_id] = seen.get(item_id, -1) + 1
        entry = projected.get(item_id)
        if entry is not None and not all(k in entry for k in ("is_projected", "value", "volume", "average_gap")):
            return "Its sales data is incomplete, so the bot skips it until it's scanned again"
        if is_self:
            if on_item_list(item_id, filters.get("NFT")):
                return "In your Never give list"
        else:
            kind = data.get("asset_type")
            if kind == "asset:18" and not config.trading["TradeForFaces"]:
                return "A face, and trading for faces is off"
            if kind == "asset:19" and not config.trading["TradeForGears"]:
                return "A gear, and trading for gears is off"
            demand = data.get("demand")
            if demand is not None and int(demand) < filters["MinDemand"]:
                return (
                    f"Demand is {DEMAND.get(int(demand), demand)}, your minimum is "
                    f"{DEMAND.get(filters['MinDemand'], filters['MinDemand'])}"
                )
            owned = account.self_duplicates.get(item_id, -1) + 1
            if owned and owned > filters["Maximum_Amount_of_Duplicate_Items"]:
                return f"You already own {owned}, the most you keep is {filters['Maximum_Amount_of_Duplicate_Items'] + 1}"
            if seen[item_id] > filters["Maximum_Amount_of_Trader_Duplicate_Items"]:
                return f"You take at most {filters['Maximum_Amount_of_Trader_Duplicate_Items'] + 1} copies from one person"
            if on_item_list(item_id, filters.get("NFR")):
                return "In your Never take list"
            entry = entry or {}
            value = data.get("value")
            valued = bool(value) and value != data.get("rap")
            if entry.get("is_projected") and (valued is False or config.projected_detection.get("Check_Valued_Items")):
                return "Projected: its RAP was pushed up, so the bot won't take it"
            if not valued and price_far_from_rap(data, config.projected_detection.get("MinPriceDifference")):
                return "Projected: its price is far from its RAP"
            if rap_spiked(data, entry, config.projected_detection.get("ValuedRAPSpike")):
                return "Projected: its RAP is far above what it usually sells for"
            if entry.get("volume") is None:
                return "No sales data yet (the bot checks sales before taking RAP items)"
            if not valued:
                sales, gap = filters["MinDailySales"], filters["MaxSalesGap"]
                if isinstance(sales, (int, float)) and float(entry.get("volume") or 0) < sales:
                    return f"Sells {float(entry.get('volume') or 0):g} times a day, your minimum is {sales:g}"
                if isinstance(gap, (int, float)) and entry.get("average_gap") is not None and float(entry["average_gap"]) > gap:
                    return f"Sells every {float(entry['average_gap']):.1f} days on average, your limit is {gap:g}"
        return None

    for page in account._tradable_pages(user_id, reuse=True):
        for item in page:
            try:
                kind = "2:" if item["itemTarget"]["itemType"] == "Bundle" else "1:"
                item_id = kind + str(item["itemTarget"]["targetId"])
            except (KeyError, TypeError):
                continue
            instances = item.get("instances")
            copies = instances if isinstance(instances, list) and instances else [instances]
            for instance in copies:
                ids.append(item_id)
                reason = why(item_id, instance)
                if left.get(item_id):
                    left[item_id] -= 1
                    reasons.append(None)
                else:
                    # None here: passes every rule we know, but wasn't kept
                    reasons.append(reason or (passes if kept_ids else "Usable, but this person was skipped"))
    return ids, reasons


def kept(inventory) -> list[str]:
    """Item ids left after your item rules (one per copy)."""
    return [item["item_id"] for item in (inventory or {}).values()]


def whole_reason(account, user_id, all_ids, reasons) -> str:
    """Why fetch_inventory gave nothing back for them at all."""
    usable = reasons.count("Usable, but this person was skipped")
    minimum = account.config.filter_users["Minimum_Total_Items"]
    if not all_ids:
        return "They have no tradeable items."
    if usable == 0:
        return "None of their items pass your item rules (see the red items for why)."
    if usable < minimum:
        return (
            f"They have {usable} usable item{'s' if usable != 1 else ''}, and you skip people "
            f"with fewer than {minimum} (Skip people with fewer items than)."
        )
    return "Their items were left out by your item rules."


METRICS = {
    # reason: (name, inventory field, min attr, max attr)
    "value_gain": ("Value", "value", "min_value_gain", "max_value_gain"),
    "overall_gain": ("Overall", "total_value", "min_overall_gain", "max_overall_gain"),
    "rap_gain": ("RAP", "rap", "min_rap_gain", "max_rap_gain"),
    "algo_gain": ("Algorithm", "rap_algorithm", "min_algo_gain", "max_algo_gain"),
}
# TradeMaker attribute -> the account setting key (for its config.cfg name)
SETTING_KEYS = {
    "min_value_gain": "Minimum_Value_Gain", "max_value_gain": "Maximum_Value_Gain",
    "min_overall_gain": "Minimum_Overall_Gain", "max_overall_gain": "Maximum_Overall_Gain",
    "min_rap_gain": "Minimum_RAP_Gain", "max_rap_gain": "Maximum_RAP_Gain",
    "min_algo_gain": "Minimum_Algo_Gain", "max_algo_gain": "Maximum_Algo_Gain",
}


def fix(attr, value, why) -> dict:
    """A setting change that would let more trades pass: where config.cfg has it."""
    from handler.account_settings import shown_name

    section, option = shown_name(SETTING_KEYS[attr])
    text = "None" if value is None else (f"{value:g}" if isinstance(value, float) else str(value))
    return {"section": section, "key": option, "value": text, "why": why}


def gain_text(n, pct) -> str:
    return f"{n:g}%" if pct else f"{n:,.0f}"


def advice(account, maker, mine, theirs, failed, fixes=None) -> list[str]:
    """
    Plain reasons no trade passed, worked out from both inventories: the
    best each failing gain could possibly be, next to what you ask for.
    fixes: a list to add setting changes to (fix()) that would let some pass.
    """
    fixes = [] if fixes is None else fixes
    stats = failed_stats(failed)
    tried = stats["tried"]
    out = []
    if not tried:
        why = (failed or {}).get("why_none")
        return [why] if why else []

    def worth(item, field):
        n = item.get(field)
        if n is None and field == "rap_algorithm":
            n = item.get("rap")
        return n or 0

    def name(item):
        return item_name(account, item["item_id"])

    most_theirs = max(1, maker.max_items_their)
    fewest_mine = max(1, maker.min_items_self)
    for reason, (label, field, low_attr, high_attr) in METRICS.items():
        below = stats["failed"].get(reason, 0)
        above = stats["failed"].get(reason + "_max", 0)
        low, low_pct, high, high_pct = gain_bounds(getattr(maker, low_attr, None), getattr(maker, high_attr, None))
        if below and below >= tried * 0.9 and low is not None:
            their_best = sorted((worth(i, field) for i in theirs.values()), reverse=True)[:most_theirs]
            my_cheapest = sorted(worth(i, field) for i in mine.values())[:fewest_mine]
            best_get, least_give = sum(their_best), sum(my_cheapest)
            need = f"{low:g}%" if low_pct else f"+{money(low)}"
            if field == "value" and best_get == 0:
                fixes.append(fix(low_attr, 0, "Their usable items have no Rolimons value, so Value can't go up"))
                rap_only = ", ".join(name(i) for i in list(theirs.values())[:4])
                out.append(
                    f"{label} gain needs {need}, but none of their usable items has a Rolimons value "
                    f"({rap_only}{'…' if len(theirs) > 4 else ''} are RAP items), so a trade with them can't gain value. "
                    "Lower Min Value Profit to 0 or turn on Skip Value Profit If No Valued Items to allow RAP-only trades."
                )
                continue
            best = best_get - least_give
            best_pct = best / least_give * 100 if least_give else 0
            if (best_pct if low_pct else best) < low:
                # Down to what's possible with these items (at least 0)
                possible = max(best_pct if low_pct else best, 0)
                fixes.append(fix(
                    low_attr, round(possible / 100, 4) if low_pct else int(possible),
                    f"The best {label} win possible with these items is {gain_text(possible, low_pct)}",
                ))
                out.append(
                    f"{label} gain needs {need}. Their best {len(their_best)} usable item(s) are worth {money(best_get)} "
                    f"and your cheapest {len(my_cheapest)} {money(least_give)}, so the best possible is "
                    f"{best_pct:+.1f}%." if low_pct else
                    f"{label} gain needs {need}. Their best {len(their_best)} usable item(s) are worth {money(best_get)} "
                    f"and your cheapest {len(my_cheapest)} {money(least_give)}, so the best possible is {best:+,.0f}."
                )
            else:
                half = low / 2
                fixes.append(fix(
                    low_attr, round(half / 100, 4) if low_pct else int(half),
                    f"Most trades won too little {label}: half of what you ask for",
                ))
                out.append(
                    f"{below:,} of {tried:,} trades won too little {label} (needs {need}). Better trades exist on "
                    "paper, but they broke another limit at the same time."
                )
        if above and above >= tried * 0.5 and high is not None:
            fixes.append(fix(high_attr, None, f"Most trades won more {label} than your max allows"))
            cap = f"{high:g}%" if high_pct else f"+{money(high)}"
            out.append(
                f"{above:,} of {tried:,} trades won more {label} than your max of {cap} (their items are worth "
                f"a lot more than yours). The max keeps offers from looking too greedy to accept; raise Max "
                f"{label} Profit to allow bigger wins."
            )
    for reason in ("min_value_of_trade", "min_rap_of_trade"):
        if stats["failed"].get(reason, 0) >= tried * 0.9:
            what = "Value" if "value" in reason else "RAP"
            out.append(f"Their items are too cheap: almost every trade was under your minimum {what} of a trade.")
    if not out:
        rows = sorted(stats["failed"].items(), key=lambda r: -r[1])[:2]
        names = [METRICS.get(r.removesuffix("_max"), (r,))[0] for r, _ in rows]
        out.append(
            f"Each trade broke a different mix of limits (most often {', '.join(names)}). "
            "None is impossible with these items, they just never fit all at once."
        )
    return out


def market_inventory(account, seed, include=(), size=MARKET_ITEMS) -> dict:
    """
    A made-up trader's inventory: MARKET_ITEMS Rolimons items around your
    items' worth, kept by the same rules as a real trader's (Never take,
    demand, faces/gears, copies you own, sales). Only items the bot scanned
    lately, so it makes no Roblox calls. include: item ids it holds for
    sure (one copy each), like ones you asked for.
    """
    config, filters = account.config, account.config.filter_items
    rng = random.Random(seed)
    projected = account.rolimon.projected_json.read_cached()
    worths = [i.get("total_value") or 0 for i in account.account_inventory.values()]
    low, high = max(min(worths) * 0.3, 1), max(worths) * 2.5
    now = time.time()
    picks = []
    for item_id, data in account.rolimon.item_data.items():
        entry = projected.get(item_id) or {}
        worth = data.get("total_value") or 0
        if not (low <= worth <= high) or now - (entry.get("timestamp") or 0) > RESCAN_AFTER_SECONDS:
            continue
        if not all(k in entry for k in ("is_projected", "value", "volume", "average_gap")):
            continue
        kind = data.get("asset_type")
        if kind == "asset:18" and not config.trading["TradeForFaces"]:
            continue
        if kind == "asset:19" and not config.trading["TradeForGears"]:
            continue
        demand = data.get("demand")
        if demand is not None and int(demand) < filters["MinDemand"]:
            continue
        if on_item_list(item_id, filters.get("NFR")):
            continue
        if account.self_duplicates.get(item_id, -1) + 1 > filters["Maximum_Amount_of_Duplicate_Items"]:
            continue
        picks.append((item_id, entry.get("collectible_item_id")))
    rng.shuffle(picks)
    forced = [(i, (projected.get(i) or {}).get("collectible_item_id")) for i in include]
    picks = forced + [p for p in picks if p[0] not in include][: max(size - len(forced), 0)]
    raw = {
        f"market-{n}": {"item_id": item_id, "collectibleItemId": collectible}
        for n, (item_id, collectible) in enumerate(picks)
    }
    return account.rolimon.add_data_to_inventory(raw, is_self=False) if raw else {}


def market_trades(account, maker, mine) -> list[dict]:
    """Trades with MARKET_TRADERS made-up traders (trader id MARKET)."""
    results = []
    for _ in range(MARKET_TRADERS):
        inventory = market_inventory(account, random.randrange(1 << 30))
        theirs_all = kept(inventory)
        theirs = {"theirs_all": theirs_all, "theirs_ok": theirs_all, "theirs_why": [None] * len(theirs_all)}
        if not inventory:
            why = "No Rolimons items near your items' worth pass your rules (or none were scanned lately)."
            results.append({"trader": MARKET, "none": why, "advice": [why], **mine, **theirs})
            continue
        trade = maker.generate_trade(
            account.account_inventory, inventory, offered=account.offered_item_counts(),
            about="Config tester -> made-up trader: ",
        )
        if not trade:
            fixes = []
            results.append({
                "trader": MARKET,
                "none": failed_text(maker.last_failed),
                "advice": advice(account, maker, account.account_inventory, inventory, maker.last_failed, fixes),
                "fixes": fixes,
                **mine,
                **theirs,
            })
            continue
        results.append({
            "trader": MARKET,
            "give": [account.account_inventory[k]["item_id"] for k in trade["self_side"]],
            "get": [inventory[k]["item_id"] for k in trade["their_side"]],
            "robux": trade.get("self_robux") or 0,
            **mine,
            **theirs,
        })
    return results


def run(argv: list[str]) -> int:
    args = [a for a in argv if a.isdigit()]
    if not args:
        print("usage: --sample-trades ACCOUNT_ID TRADER_ID...")
        return 2
    account_id, traders = int(args[0]), [int(a) for a in args[1:]]
    result = {"results": []}
    try:
        result["results"] = sample(account_id, traders)
    except exceptions_types.TradebotError as e:
        result["error"] = str(e)
    print("SAMPLE_TRADES " + json.dumps(result), flush=True)
    return 0


def sample(account_id: int, traders: list[int]) -> list[dict]:
    from roblox_api import RobloxAPI

    saved = JsonHandler("cookies.json").read_data().get("roblox_accounts", [])
    entry = next((a for a in saved if str(a.get("user_id")) == str(account_id)), None)
    if entry is None:
        raise exceptions_types.TradebotError("That account isn't in cookies.json")
    account = RobloxAPI(cookie={".ROBLOSECURITY": entry["cookie"]}, auth_secret=entry.get("auth_secret"))
    if not account.refresh_self_inventory():
        raise exceptions_types.TradebotError(f"{account.username} has no items it can trade")
    maker = account.trade_maker
    maker.trade_timeout = min(maker.trade_timeout or MAX_SECONDS, MAX_SECONDS)
    mine_ok = kept(account.account_inventory)
    mine_all, mine_why = inventory_with_reasons(account, account.account_id, mine_ok)
    mine = {"mine_all": mine_all, "mine_ok": mine_ok, "mine_why": mine_why}

    results = []
    if MARKET in traders:
        traders = [t for t in traders if t != MARKET]
        results += market_trades(account, maker, mine)
    for trader in traders:
        try:
            inventory = account.fetch_inventory(trader, reuse=True)
        except exceptions_types.InventoryUnavailable as e:
            results.append({"trader": trader, "error": f"Couldn't load their inventory: {e.cause}"})
            continue
        except exceptions_types.TradebotError as e:
            results.append({"trader": trader, "error": str(e)})
            continue
        theirs_ok = kept(inventory)
        theirs_all, theirs_why = inventory_with_reasons(account, trader, theirs_ok)
        theirs = {"theirs_all": theirs_all, "theirs_ok": theirs_ok, "theirs_why": theirs_why}
        if not inventory:
            # fetch_inventory gives nothing back for the whole person (too
            # few items left): those copies aren't usable even if they pass
            reason = whole_reason(account, trader, theirs_all, theirs_why)
            results.append({"trader": trader, "none": reason, "advice": [reason], **mine, **theirs})
            continue
        log(f"[TESTER] Trying a trade with {trader}", dontPrint=True)
        trade = maker.generate_trade(
            account.account_inventory,
            inventory,
            offered=account.offered_item_counts(),
            about=f"Config tester -> {trader}: ",
        )
        if not trade:
            fixes = []
            results.append({
                "trader": trader,
                "none": failed_text(maker.last_failed),
                "advice": advice(account, maker, account.account_inventory, inventory, maker.last_failed, fixes),
                "fixes": fixes,
                **mine,
                **theirs,
            })
            continue
        # By inventory key, so two of the same item stay two
        results.append({
            "trader": trader,
            "give": [account.account_inventory[k]["item_id"] for k in trade["self_side"]],
            "get": [inventory[k]["item_id"] for k in trade["their_side"]],
            "robux": trade.get("self_robux") or 0,
            **mine,
            **theirs,
        })
    return results
