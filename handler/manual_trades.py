"""
Trades made by hand on the web page (counters to inbounds).

--trade-options JSON: trades the bot could send someone, made with your item
rules and the gains in JSON instead of config.cfg's. Sends nothing.
  {"account", "trader", "gains": {"Minimum_Overall_Gain": 100, ...},
   "pin_give": [item ids that must be in the trade], "pin_get": [...],
   "original": {"self": [...], "their": [...]} for a counter (their trade),
   "base": "inbound" (default: the [Inbounds] gains) or "trading",
   "only_gains": true = every gain not in "gains" is off,
   trader 0 = nobody in particular: a made-up trader holding Rolimons items,
   "self_user": someone else's id for "your" side (the account only loads
   the inventories; those trades can't be sent)}
  Prints "TRADE_OPTIONS {"options": [{"give", "get", "robux"}], "none"?}".

--send-trade JSON: sends one trade, or a counter to an inbound.
  {"account", "trader", "give": [item ids], "get": [item ids], "robux",
   "counter_of": inbound trade id or null}
  Prints "SENT_TRADE {"trade_id"}" or {"error"}.

--trade-action JSON: accepts or declines incoming trades.
  {"account", "action": "accept" or "decline", "trade_ids": [...],
   "traders": {trade id: trader id}, "profits": {trade id: overall win}}
  (traders/profits only matter for accepts: they go in the inbound stats)
  Prints "TRADE_ACTION {"done": {trade id: status}, "failed": {trade id: why}}".
"""

import json
import random
from collections import Counter

from handler import exceptions_types
from handler.handle_json import JsonHandler
from handler.handle_logs import log
from handler.sample_trades import MARKET, market_inventory
from trade_algorithm import TradeMaker, failed_text

OPTIONS = 20
# Items the made-up trader holds (trader 0)
MARKET_HELPER_ITEMS = 80
# The gains "only_gains" turns off unless given
GAIN_KEYS = (
    "Minimum_Overall_Gain", "Maximum_Overall_Gain", "Minimum_Value_Gain", "Maximum_Value_Gain",
    "Minimum_RAP_Gain", "Maximum_RAP_Gain", "Minimum_Algo_Gain", "Maximum_Algo_Gain",
)
# Seconds the search may take
MAX_SECONDS = 30


def load_account(account_id, need_items=True):
    from roblox_api import RobloxAPI

    saved = JsonHandler("cookies.json").read_data().get("roblox_accounts", [])
    entry = next((a for a in saved if str(a.get("user_id")) == str(account_id)), None)
    if entry is None:
        raise exceptions_types.TradebotError("That account isn't in cookies.json")
    account = RobloxAPI(cookie={".ROBLOSECURITY": entry["cookie"]}, auth_secret=entry.get("auth_secret"))
    if need_items and not account.account_inventory:
        raise exceptions_types.TradebotError(f"{account.username} has no items it can trade")
    return account


def pinned_keys(inventory, item_ids) -> list | None:
    """Inventory keys for item ids (one key per copy asked for), None if one is missing."""
    keys, used = [], set()
    for item_id in item_ids:
        key = next((k for k, v in inventory.items() if v["item_id"] == item_id and k not in used), None)
        if key is None:
            return None
        used.add(key)
        keys.append(key)
    return keys


def options(request: dict) -> dict:
    account = load_account(request["account"])
    trader = int(request["trader"])
    inbounds = account.config.inbounds
    if trader == MARKET:
        # Nobody in particular: a made-up trader with Rolimons items (and
        # the items you pinned to get)
        their_inventory = market_inventory(
            account, random.randrange(1 << 30), include=request.get("pin_get") or [], size=MARKET_HELPER_ITEMS,
        )
    else:
        their_inventory = account.fetch_inventory(
            trader, max_owned=inbounds["Max_Duplicates"], max_from_trader=inbounds["Max_Trader_Duplicates"],
            counter=True,
        )
    if not their_inventory:
        return {"options": [], "none": "They have no items that pass your item rules."}
    mine = account.account_inventory
    self_user = request.get("self_user")
    if self_user:
        # Another user's side, loaded like a trader's (your rules for items
        # you'd get apply to both sides)
        mine = account.fetch_inventory(
            int(self_user), max_owned=inbounds["Max_Duplicates"], max_from_trader=inbounds["Max_Trader_Duplicates"],
        )
        if not mine:
            return {"options": [], "none": "Your side's user has no items that pass your item rules."}
    theirs = their_inventory
    pin_give, pin_get = request.get("pin_give") or [], request.get("pin_get") or []
    give_keys, get_keys = pinned_keys(mine, pin_give), pinned_keys(theirs, pin_get)
    if give_keys is None:
        return {"options": [], "none": "One of the items you picked to give isn't usable (on hold, or left out by your item rules)."}
    if get_keys is None:
        return {"options": [], "none": "One of the items you picked to get isn't usable (left out by your item rules)."}

    base = {} if request.get("base") == "trading" else (inbounds.get("Gains") or {})
    if request.get("only_gains"):
        base = {key: None for key in GAIN_KEYS}
    maker = TradeMaker(config=account.config, gains={**base, **(request.get("gains") or {})})
    maker.trade_timeout = MAX_SECONDS
    maker.keep_trades = OPTIONS * 25
    trade = maker.generate_trade(
        mine, theirs, offered=None if self_user else account.offered_item_counts(),
        give=give_keys or None, wanted=get_keys or None,
        # A counter: their trade's items are tried first
        original=request.get("original"), counter_trade=bool(request.get("original")),
        about=f"Web page options -> {trader}: ",
    )
    kept = list(getattr(maker.last_picker, "kept", []))
    if trade:
        kept.insert(0, trade)

    def has_all(side, keys):
        return Counter(keys) <= Counter(side)

    # Closest to their trade first (counters), then the smallest win: the
    # likeliest to be accepted
    def overall(t):
        return t.get("their_overall_value", 0) - t.get("self_overall_value", 0)

    kept.sort(key=lambda t: (t.get("changes", 0), overall(t)))
    seen, out = set(), []
    for t in kept:
        if not (has_all(t["self_side"], give_keys) and has_all(t["their_side"], get_keys)):
            continue
        give = sorted(mine[k]["item_id"] for k in t["self_side"])
        get = sorted(theirs[k]["item_id"] for k in t["their_side"])
        robux = t.get("self_robux") or 0
        sig = (tuple(give), tuple(get), robux)
        if sig in seen:
            continue
        seen.add(sig)
        out.append({"give": give, "get": get, "robux": robux})
        if len(out) >= OPTIONS:
            break
    result = {"options": out}
    if not out:
        result["none"] = failed_text(maker.last_failed)
    return result


def instance_ids(account, user_id, item_ids) -> list:
    """collectibleItemInstanceIds for item ids (one per copy), from their inventory."""
    want = Counter(item_ids)
    found = []
    for page in account._tradable_pages(user_id, reuse=False):
        for item in page:
            try:
                kind = "2:" if item["itemTarget"]["itemType"] == "Bundle" else "1:"
                item_id = kind + str(item["itemTarget"]["targetId"])
            except (KeyError, TypeError):
                continue
            instances = item.get("instances")
            copies = instances if isinstance(instances, list) else [instances]
            for instance in copies:
                if want[item_id] > 0 and instance and not instance.get("isOnHold"):
                    found.append(str(instance.get("collectibleItemInstanceId")))
                    want[item_id] -= 1
    missing = [i for i, n in want.items() if n > 0]
    if missing:
        raise exceptions_types.TradebotError(f"Not in the inventory anymore (or on hold): {', '.join(missing)}")
    return found


def send(request: dict) -> dict:
    account = load_account(request["account"])
    trader = int(request["trader"])
    counter_of = request.get("counter_of")
    give = instance_ids(account, account.account_id, request.get("give") or [])
    get = instance_ids(account, trader, request.get("get") or [])
    if not give or not get:
        raise exceptions_types.TradebotError("Both sides need at least one item.")
    trade_id = account.send_trade(
        trader, give, get,
        self_robux=request.get("robux") or None,
        counter_trade=counter_of is not None,
        counter_id=counter_of,
    )
    what = f"countered {counter_of}" if counter_of else "sent a trade"
    log(f"[TRADING] {account.username} {what} to {trader} from the web page (trade {trade_id})")
    partners = getattr(account, "partners", None)
    if partners is not None and trade_id:
        partners.record_sent(trade_id, trader, source="manual")
    return {"trade_id": trade_id}


def trade_action(request: dict) -> dict:
    action = request.get("action")
    if action not in ("accept", "decline"):
        raise exceptions_types.TradebotError("Unknown action")
    account = load_account(request["account"], need_items=False)
    traders, profits = request.get("traders") or {}, request.get("profits") or {}
    done, failed = {}, {}
    for trade_id in request.get("trade_ids") or []:
        trade_id = str(int(trade_id))
        try:
            if action == "decline":
                if account._decline_trade(trade_id):
                    done[trade_id] = "Declined"
                else:
                    failed[trade_id] = "Roblox didn't decline it."
                continue
            if not account._accept_trade(trade_id):
                failed[trade_id] = "Roblox refused it (the trade is gone, or an item moved)."
                continue
            # Roblox answering the accept doesn't mean the trade went through
            status = account._accepted_status(trade_id) or "Unknown"
            done[trade_id] = status
            trader, profit = traders.get(trade_id), profits.get(trade_id)
            if status == "Completed" and trader is not None and profit is not None:
                account.inbound_accepts.record(trade_id, trader, profit)
            log(f"[INBOUND] {account.username} accepted {trade_id} from the web page ({status})")
        except exceptions_types.CookieInvalid:
            raise
        except exceptions_types.TradebotError as e:
            failed[trade_id] = str(e)
    if action == "decline" and done:
        log(f"[INBOUND] {account.username} declined {len(done)} trade(s) from the web page")
    return {"done": done, "failed": failed}


def run(flag: str, argv: list[str]) -> int:
    tag = {"--trade-options": "TRADE_OPTIONS", "--send-trade": "SENT_TRADE", "--trade-action": "TRADE_ACTION"}[flag]
    actions = {"--trade-options": options, "--send-trade": send, "--trade-action": trade_action}
    try:
        request = json.loads(argv[0])
        result = actions[flag](request)
    except (IndexError, ValueError, KeyError) as e:
        result = {"error": f"Bad request: {e}"}
    except exceptions_types.TradebotError as e:
        result = {"error": str(e)}
    print(f"{tag} " + json.dumps(result), flush=True)
    return 0
