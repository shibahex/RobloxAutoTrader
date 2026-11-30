"""
[Trade Partners]: who gets an account's limited trades (about 100 a day).

Remembers every trade the bot sends and what became of it (accepted,
declined, expired, countered) in trade_partners.json, and uses that to:
  - give each outcome its own cooldown, and stop after Max Declines
  - learn how often each source (trade ads, item owners) and
    each scanned item leads to an accepted trade
  - guess a trader's chance of accepting, to send the best of several trades
  - learn how much a trade can show them losing (by Rolimons value, RAP,
    demand, upgrade / downgrade) and still get accepted, to pick the trade
    with the most likely profit
  - pace sends (Max Trades Per Hour) and keep some for priority trades
Also: Roblox presence (who's online now), Rolimons profiles (last online,
how often they trade, value graph, wishlist and NFT list), and matching what
a trade ad asks for.
"""

import collections
import json
import os
import threading
import time


from handler.exceptions_types import TradebotError
from handler.handle_logs import log

FILE = "trade_partners.json"
SECONDS_PER_DAY = 86400
# Roblox's trade statuses -> what became of our trade
OUTCOMES = {
    "Completed": "accepted",
    "Declined": "declined",
    "Expired": "expired",
    "Countered": "countered",
}
# How many results a source needs before its own accept rate is trusted as
# much as the overall rate (smoothing for sources with few trades)
PRIOR_WEIGHT = 10
# Accept rate assumed before any trade has a result
DEFAULT_ACCEPT_RATE = 0.05
# Online / offline can make a trader at most this many times more (or less)
# likely to accept
MAX_LIFT = 4
# Sends older than this are forgotten (declines too, for Max Declines)
KEEP_DAYS = 90
# A trader one account couldn't trade with is passed to the others for this long
HANDOFF_HOURS = 2
# A claim on a trader that was never let go (a crash mid-trade) runs out after this
CLAIM_MINUTES = 30

PRESENCE_URL = "https://presence.roblox.com/v1/presence/users"
PRESENCE_BATCH = 50
# Roblox presence types: 0 offline, 1 online, 2 in game, 3 in Studio, 4 invisible
ONLINE_TYPES = {1, 2, 3}

# Before results come in (PRIOR_WEIGHT results per bucket count as much as
# these). From accepted trades in webhook history: 16 of 24 accepted
# outbounds looked even or better to the trader on Rolimons value or RAP,
# and their Overall loss was usually 0-10% (median 6%), rarely over 15%.
# best: their better of value and RAP. overall: their Overall gain.
VIEW_PRIORS = {
    "best": {"even": 2.0, "-2-5%": 1.0, "-5-10%": 0.6, "-10%+": 0.4},
    "overall": {"gains": 1.5, "-0-5%": 1.2, "-5-10%": 1.0, "-10-15%": 0.8, "-15%+": 0.4},
}
BEST_BUCKETS = ("even", "-2-5%", "-5-10%", "-10%+")

PROFILE_URL = "https://www.rolimons.com/player/{}"
# Days of a Rolimons value graph used for activity and value growth
PROFILE_DAYS = 30
# Trade ads posted for a trader to count as posting "many"
MANY_TRADE_ADS = 20

# Trade ad request tags -> our Pick Trade By. Their "upgrade" means they give
# more, smaller items for fewer, bigger ones: a downgrade for us
AD_TAG_PICKS = {"upgrade": "downgrade", "downgrade": "upgrade"}
# How their latest trade ad fits a trade (ad_match), before results come in.
# A guess: results replace it like the others (PRIOR_WEIGHT)
AD_PRIORS = {"match": 2.0, "tag": 1.3, "no_match": 0.8}

# The numbers recent trade ads use for request tags (Rolimons' tradeads.js)
AD_TAG_NAMES = {
    1: "demand", 2: "rares", 3: "robux", 4: "any", 5: "upgrade",
    6: "downgrade", 7: "rap", 8: "wishlist", 9: "projecteds", 10: "adds",
}


def outcome_of(status) -> str | None:
    return OUTCOMES.get(str(status or ""))


class PartnerHistory:
    """
    {"sent": {trade id: {"trader", "at", "source", "online", "priority",
                         "outcome", "done_at"}}}
    Kept per account, like CounterHistory. path None = in memory only (tests).
    """

    # trade_partners.json, shared by every account
    _lock = threading.Lock()

    def __init__(self, settings: dict, path=FILE, account_id="", clock=time.time):
        self.settings = settings
        self.path = path
        self.account = str(account_id)
        self.clock = clock
        # Other accounts' threads read this account's trades (on_cooldown,
        # rates) while its own threads record new ones
        self._mutex = threading.RLock()
        self.data = self._load()
        self.data.setdefault("sent", {})

    def _load(self) -> dict:
        if not self.path or not os.path.exists(self.path):
            return {}
        try:
            with open(self.path, encoding="utf-8") as f:
                data = json.load(f).get(self.account, {})
                return data if isinstance(data, dict) else {}
        except (OSError, ValueError, AttributeError):
            return {}

    def _save(self):
        if not self.path:
            return
        with self._mutex, self._lock:
            try:
                with open(self.path, encoding="utf-8") as f:
                    everyone = json.load(f)
            except (OSError, ValueError):
                everyone = {}
            everyone[self.account] = self.data
            tmp = self.path + ".tmp"
            with open(tmp, "w", encoding="utf-8") as f:
                json.dump(everyone, f)
            os.replace(tmp, self.path)

    @property
    def sent(self) -> dict:
        return self.data["sent"]

    def _entries(self) -> list:
        """A copy of the sent trades, safe to loop over while another thread records one."""
        with self._mutex:
            return list(self.sent.values())

    def _forget_old(self):
        cutoff = self.clock() - KEEP_DAYS * SECONDS_PER_DAY
        with self._mutex:
            for trade_id in [t for t, e in self.sent.items() if e.get("at", 0) < cutoff]:
                del self.sent[trade_id]

    def record_sent(
        self, trade_id, trader, source="unknown", online=None, priority=False, traits=None,
        view=None,
    ):
        """
        A trade the bot just sent. source: where the trader came from.
        traits: what their Rolimons profile says (profile_traits).
        view: how the trade looked to them and to us (trade_view).
        """
        if trade_id is None:
            return
        with self._mutex:
            self._forget_old()
            self.sent[str(trade_id)] = {
                "trader": int(trader),
                "at": self.clock(),
                "source": source or "unknown",
                "online": online,
                "priority": bool(priority),
                "traits": dict(traits or {}),
                "view": dict(view) if view else None,
                "outcome": None,
            }
            self._save()

    def note_outcomes(self, statuses: dict) -> int:
        """
        statuses: trade id -> Roblox status (from the inactive trades list).
        Records what became of our sent trades. Returns how many were new.
        """
        new = 0
        with self._mutex:
            for trade_id, status in statuses.items():
                entry = self.sent.get(str(trade_id))
                outcome = outcome_of(status)
                if entry is None or outcome is None or entry.get("outcome") == outcome:
                    continue
                entry["outcome"] = outcome
                entry["done_at"] = self.clock()
                new += 1
            if new:
                self._save()
        return new

    def known_outcome(self, trade_id) -> str | None:
        entry = self.sent.get(str(trade_id))
        return entry.get("outcome") if entry else None

    # --- Cooldowns ---

    def cooldown_days(self, outcome) -> float:
        s = self.settings
        return {
            "accepted": s["Accepted_Cooldown_Days"],
            "declined": s["Declined_Cooldown_Days"],
            "expired": s["Expired_Cooldown_Days"],
        }.get(outcome, s["Default_Cooldown_Days"])

    def declines(self, trader) -> int:
        return sum(
            1
            for e in self._entries()
            if e["trader"] == int(trader) and e.get("outcome") == "declined"
        )

    def on_cooldown(self) -> set:
        """
        Traders who shouldn't get a trade yet: each of our sent trades keeps
        its trader away for its outcome's cooldown (counted from when it was
        sent), and Max Declines keeps them away for good.
        """
        now = self.clock()
        skip = set()
        max_declines = self.settings.get("Max_Declines")
        declines = {}
        for entry in self._entries():
            trader = entry["trader"]
            if entry.get("outcome") == "declined":
                declines[trader] = declines.get(trader, 0) + 1
            days = self.cooldown_days(entry.get("outcome"))
            if now - entry.get("at", 0) < days * SECONDS_PER_DAY:
                skip.add(trader)
        if max_declines:
            skip.update(t for t, n in declines.items() if n >= max_declines)
        return skip

    # --- Pacing ---

    def sent_within(self, seconds, priority_only=False) -> int:
        cutoff = self.clock() - seconds
        return sum(
            1
            for e in self._entries()
            if e.get("at", 0) >= cutoff and (e.get("priority") or not priority_only)
        )

    def limit_window(self) -> tuple[float, int] | None:
        """
        Roblox's trade limit counts trades (not counters) in 24 hour windows:
        a window starts at the first trade after the last one ran out, and
        its count starts over at 0. Returns (when the current window started,
        trades in it), or None when there's no window open.
        """
        times = sorted(e.get("at", 0) for e in self._entries() if e.get("source") != "counter")
        start, count = None, 0
        for at in times:
            if start is None or at >= start + SECONDS_PER_DAY:
                start, count = at, 0
            count += 1
        if start is None or self.clock() >= start + SECONDS_PER_DAY:
            return None
        return start, count

    def oldest_within(self, seconds) -> float | None:
        cutoff = self.clock() - seconds
        times = [e["at"] for e in self._entries() if e.get("at", 0) >= cutoff]
        return min(times) if times else None

    def pace_wait(self) -> float:
        """
        Seconds until Max Trades Per Hour lets another trade out (0 = now).
        """
        limit = self.settings.get("Max_Trades_Per_Hour")
        if not limit or self.sent_within(3600) < limit:
            return 0
        oldest = self.oldest_within(3600)
        return max(0.0, oldest + 3600 - self.clock()) if oldest else 0

    def only_priority(self) -> bool:
        """
        True once a normal trade would eat into Reserved Trades: the last 24
        hours' sends have reached Daily Trade Limit - Reserved Trades.
        """
        reserved = self.settings.get("Reserved_Trades") or 0
        if not reserved:
            return False
        limit = self.settings.get("Daily_Trade_Limit") or 100
        return self.sent_within(SECONDS_PER_DAY) >= max(0, limit - reserved)

    # --- Learning ---

    def _rate(self, entries, prior) -> float:
        decided = [e for e in entries if e.get("outcome")]
        accepted = sum(1 for e in decided if e["outcome"] == "accepted")
        return (accepted + prior * PRIOR_WEIGHT) / (len(decided) + PRIOR_WEIGHT)

    def overall_rate(self) -> float:
        return self._rate(self._entries(), DEFAULT_ACCEPT_RATE)

    def source_rate(self, source) -> float:
        """Smoothed accept rate of trades to traders from this source."""
        entries = [e for e in self._entries() if e.get("source") == source]
        return self._rate(entries, self.overall_rate())

    def kind_rate(self, kind) -> float:
        """Like source_rate, for every source of a kind ("owners" covers each item)."""
        entries = [
            e for e in self._entries()
            if str(e.get("source", "")).split(":", 1)[0] == kind
        ]
        return self._rate(entries, self.overall_rate())

    def _lift(self, matches) -> float:
        """How many times more often the trades matching this accepted than average."""
        overall = self.overall_rate()
        if overall <= 0:
            return 1.0
        same = [e for e in self._entries() if matches(e)]
        return min(max(self._rate(same, overall) / overall, 1 / MAX_LIFT), MAX_LIFT)

    def accept_chance(self, trader, source, online=None, traits=None) -> float:
        """
        Best guess of how likely this trader accepts: their source's rate,
        times how much more often online (or offline) traders accept, times
        the same for each Rolimons profile trait (profile_traits), and at
        least their own rate if they accepted before.
        """
        overall = self.overall_rate()
        kind = str(source or "").split(":", 1)[0]
        chance = self.source_rate(source) if ":" not in str(source) else (
            # One scanned item has few results: lean on its kind's rate
            (self.source_rate(source) + self.kind_rate(kind)) / 2
        )
        if online is not None:
            chance *= self._lift(lambda e: e.get("online") is online)
        for name, value in (traits or {}).items():
            chance *= self._lift(
                lambda e, name=name, value=value: (e.get("traits") or {}).get(name) == value
            )
        own = [e for e in self._entries() if e["trader"] == int(trader)]
        if any(e.get("outcome") == "accepted" for e in own):
            chance = max(chance, self._rate(own, overall))
        return min(chance, 1.0)

    def view_lifts(self) -> dict:
        """
        For each part of how a trade looks to them (VIEW_FEATURES): bucket ->
        how many times more often trades in it were accepted than average.
        """
        overall = self.overall_rate()
        lifts = {}
        for name, bucket_of in VIEW_FEATURES.items():
            groups = {}
            for e in self._entries():
                if e.get("view"):
                    groups.setdefault(bucket_of(e["view"]), []).append(e)
            prior = VIEW_PRIORS.get(name, {})
            table = {}
            for bucket in set(groups) | set(prior):
                rate = self._rate(groups.get(bucket, []), overall * prior.get(bucket, 1.0))
                table[bucket] = (
                    min(max(rate / overall, 1 / MAX_LIFT), MAX_LIFT) if overall > 0 else 1.0
                )
            lifts[name] = table
        return lifts

    def ad_lifts(self) -> dict:
        """ad_match bucket -> how much more often those trades were accepted."""
        overall = self.overall_rate()
        lifts = {}
        for bucket, prior in AD_PRIORS.items():
            same = [e for e in self._entries() if (e.get("traits") or {}).get("ad") == bucket]
            rate = self._rate(same, overall * prior)
            lifts[bucket] = min(max(rate / overall, 1 / MAX_LIFT), MAX_LIFT) if overall > 0 else 1.0
        return lifts

    def trade_chance(self, trader, source, online=None, traits=None, ad=None):
        """
        A function giving each of this trader's trades its accept chance: the
        trader's (accept_chance) times how much more often trades that look
        like it to them got accepted (view_lifts), and that fit their trade ad
        like it does (ad_match). Worked out once, so it's cheap enough to run
        on every trade that passes.
        """
        base = self.accept_chance(trader, source, online, traits)
        lifts = self.view_lifts()
        ad_lifts = self.ad_lifts() if ad else {}

        def chance(trade) -> float:
            view = trade_view(trade)
            result = base
            for name, bucket_of in VIEW_FEATURES.items():
                result *= lifts[name].get(bucket_of(view), 1.0)
            if ad:
                result *= ad_lifts.get(ad_match(trade, ad, view), 1.0)
            return min(result, 1.0)

        return chance

    def curve_summary(self) -> str:
        """Accept rate by how the trade looked to them: their better of value and RAP."""
        counts = {}
        for e in self._entries():
            if e.get("outcome") and e.get("view"):
                bucket = VIEW_FEATURES["best"](e["view"])
                done, accepted = counts.get(bucket, (0, 0))
                counts[bucket] = (done + 1, accepted + (e["outcome"] == "accepted"))
        return ", ".join(
            f"{bucket} {counts[bucket][1]}/{counts[bucket][0]}"
            for bucket in BEST_BUCKETS
            if bucket in counts
        )

    def item_weight(self, item_id) -> float:
        """How much more often owners of this item accept than average (for picking items to scan)."""
        overall = self.overall_rate()
        if overall <= 0:
            return 1.0
        return min(max(self.source_rate(f"owners:{item_id}") / overall, 1 / MAX_LIFT), MAX_LIFT)

    def trait_summary(self) -> str:
        """Accept rate per Rolimons profile trait, for the log."""
        counts = {}
        for e in self._entries():
            if not e.get("outcome"):
                continue
            for name, value in (e.get("traits") or {}).items():
                done, accepted = counts.get((name, value), (0, 0))
                counts[(name, value)] = (done + 1, accepted + (e["outcome"] == "accepted"))
        return ", ".join(
            f"{name} {value} {accepted}/{done}"
            for (name, value), (done, accepted) in sorted(counts.items())
        )

    def summary(self) -> str:
        """Accept rate per kind of source, for the log."""
        kinds = {}
        for e in self._entries():
            if not e.get("outcome"):
                continue
            kind = str(e.get("source", "unknown")).split(":", 1)[0]
            done, accepted = kinds.get(kind, (0, 0))
            kinds[kind] = (done + 1, accepted + (e["outcome"] == "accepted"))
        return ", ".join(
            f"{kind} {accepted}/{done} accepted"
            for kind, (done, accepted) in sorted(kinds.items())
        )


def our_profit(trade: dict) -> float:
    """The trade's profit the way we see it: its Overall profit."""
    return (
        trade.get("their_overall_value", 0)
        - trade.get("self_overall_value", 0)
        - (trade.get("self_robux") or 0)
    )


def _best_bucket(pct: float) -> str:
    if pct >= -0.02:
        return "even"  # within 2% looks even
    if pct > -0.05:
        return "-2-5%"
    if pct > -0.10:
        return "-5-10%"
    return "-10%+"


def _overall_bucket(pct: float) -> str:
    if pct >= 0:
        return "gains"
    if pct > -0.05:
        return "-0-5%"
    if pct > -0.10:
        return "-5-10%"
    if pct > -0.15:
        return "-10-15%"
    return "-15%+"


def trade_view(trade: dict) -> dict:
    """
    How the trade looks to the trader (what Rolimons and Roblox's trade
    window show them), and to us:
      value_pct   their Overall gain (Rolimons value, RAP for unvalued
                  items) as a share of what they give: -0.05 = they lose 5%
      rap_pct     the same in RAP
      value_gain_pct  their Rolimons value gain (RAP items count 0), as a
                  share of what they give
      best_pct    the better of value_gain_pct and rap_pct (rap_pct when no
                  valued items are in the trade): value traders look at
                  value, RAP traders at RAP
      demand      Rolimons demand they get minus demand they give
      items       items they give minus items they get (above 0 = an
                  upgrade for them)
      our_profit  see our_profit
    """
    robux = trade.get("self_robux") or 0
    they_get = (trade.get("self_overall_value") or 0) + robux
    they_give = trade.get("their_overall_value") or 0
    rap_get = (trade.get("self_rap") or 0) + robux
    rap_give = trade.get("their_rap") or 0
    rap_pct = (rap_get - rap_give) / rap_give if rap_give else 0.0
    value_get = trade.get("self_value") or 0
    value_give = trade.get("their_value") or 0
    value_gain_pct = (value_get - value_give) / they_give if they_give else 0.0
    return {
        "value_pct": (they_get - they_give) / they_give if they_give else 0.0,
        "rap_pct": rap_pct,
        "value_gain_pct": value_gain_pct,
        "best_pct": max(rap_pct, value_gain_pct) if value_get or value_give else rap_pct,
        "demand": (trade.get("self_demand") or 0) - (trade.get("their_demand") or 0),
        "items": (trade.get("num_items_their") or 0) - (trade.get("num_items_self") or 0),
        "our_profit": our_profit(trade),
    }


# The parts of trade_view the accept chance learns from, each as a few buckets
VIEW_FEATURES = {
    "best": lambda view: _best_bucket(view.get("best_pct", view.get("rap_pct", 0.0))),
    "overall": lambda view: _overall_bucket(view.get("value_pct", 0.0)),
    "demand": lambda view: (
        "gains" if view["demand"] > 0 else "loses" if view["demand"] < 0 else "even"
    ),
    "shape": lambda view: (
        "upgrade" if view["items"] > 0 else "downgrade" if view["items"] < 0 else "even"
    ),
}


def trade_score(trade: dict, chance: float, compare_by: str) -> tuple:
    """
    Compare Traders: higher is better. compare_by:
      accept_chance    most likely to be accepted, then most profit
      likely_profit    chance x our profit (our_profit)
      profit           most profit (our_profit)
    """
    profit = our_profit(trade)
    if compare_by == "likely_profit":
        return (chance * profit, chance)
    if compare_by == "profit":
        return (profit, chance)
    return (chance, profit)


def fetch_presence(request_handler, user_ids) -> dict:
    """
    user id -> True (online, in a game or in Studio) / False (offline).
    Users Roblox didn't answer for are left out.
    """
    online = {}
    ids = [int(u) for u in user_ids]
    for start in range(0, len(ids), PRESENCE_BATCH):
        batch = ids[start:start + PRESENCE_BATCH]
        try:
            response = request_handler.requestAPI(
                PRESENCE_URL, "post", payload={"userIds": batch}
            )
            presences = response.json().get("userPresences") or []
        except (TradebotError, ValueError, AttributeError) as e:
            log(f"[PARTNERS] Couldn't check who's online: {e}", dontPrint=True)
            continue
        for presence in presences:
            user = presence.get("userId")
            if user is not None:
                online[int(user)] = presence.get("userPresenceType") in ONLINE_TYPES
    return online


def online_first(user_ids, online: dict) -> list:
    """Online users first, keeping the order otherwise."""
    return sorted(user_ids, key=lambda u: not online.get(int(u), False))


def _page_var(html: str, name: str):
    """A JSON value assigned to `var name = ...` in a Rolimons page."""
    raw = html.split(f"var {name}", 1)[1].split("=", 1)[1].lstrip()
    return json.JSONDecoder().raw_decode(raw)[0]


def _item_ids(values) -> set:
    """Item ids from a profile list: a plain list or {"assets": [...]}."""
    if isinstance(values, dict):
        values = values.get("assets")
    return {f"1:{v}" for v in values or [] if str(v).isdigit()}


def parse_profile(html: str) -> dict | None:
    """
    What a Rolimons player page says about the trader, or None if the page
    format changed:
      last_online    unix time of their last Roblox activity (None = unknown)
      trade_ads      how many trade ads they've posted
      wishlist       item ids they want ("1:123")
      nft            item ids they won't trade
      active_days    days of the last PROFILE_DAYS their item count changed
      value_growth   how much their value changed over those days (0.2 = +20%)
    """
    try:
        details = _page_var(html, "player_details_data")
        chart = _page_var(html, "chart_data")
    except (IndexError, ValueError):
        return None
    if not isinstance(details, dict) or not isinstance(chart, dict):
        return None
    values = (chart.get("value") or [])[-(PROFILE_DAYS + 1):]
    counts = (chart.get("num_limiteds") or [])[-(PROFILE_DAYS + 1):]
    active = sum(1 for a, b in zip(counts, counts[1:]) if a != b)
    growth = None
    if len(values) > 1 and values[0]:
        growth = (values[-1] - values[0]) / values[0]
    return {
        "last_online": details.get("last_roblox_activity_ts"),
        "trade_ads": details.get("trade_ad_count") or 0,
        "wishlist": _item_ids(details.get("wishlist")),
        "nft": _item_ids(details.get("nft_list")),
        "active_days": active if len(counts) > 1 else None,
        "value_growth": growth,
    }


def profile_skip_reason(profile, settings, now=None, posting_ads=False) -> str | None:
    """
    Why a trader's Rolimons profile rules them out, or None. Unknowns pass.
    posting_ads: they just posted a trade ad, so they're active right now:
    Max Days Offline and Min Active Days don't apply.
    """
    if not profile:
        return None
    now = time.time() if now is None else now
    limit = settings.get("Max_Days_Offline")
    last = profile.get("last_online")
    if limit is not None and last and not posting_ads:
        days = (now - last) / SECONDS_PER_DAY
        if days > limit:
            return f"last online {days:.1f} days ago (Max Days Offline)"
    active = profile.get("active_days")
    least = settings.get("Min_Active_Days")
    if least is not None and active is not None and active < least and not posting_ads:
        return f"traded on {active} of the last {PROFILE_DAYS} days (Min Active Days)"
    growth = profile.get("value_growth")
    if growth is not None:
        low, high = settings.get("Min_Value_Growth"), settings.get("Max_Value_Growth")
        if low is not None and growth < low:
            return f"value changed {growth:+.0%} in {PROFILE_DAYS} days (Min Value Growth)"
        if high is not None and growth > high:
            return f"value changed {growth:+.0%} in {PROFILE_DAYS} days (Max Value Growth)"
    return None


def profile_traits(profile) -> dict:
    """
    Coarse buckets of a profile, learned like online / offline (see
    accept_chance). Coarse so each has enough results to mean something.
    """
    if not profile:
        return {}
    traits = {}
    active = profile.get("active_days")
    if active is not None:
        traits["activity"] = "none" if active == 0 else "some" if active < 8 else "high"
    growth = profile.get("value_growth")
    if growth is not None:
        traits["growth"] = "down" if growth < -0.1 else "up" if growth > 0.1 else "flat"
    # Trade ads they've ever posted (Rolimons only gives the total)
    ads = profile.get("trade_ads") or 0
    traits["ads"] = "none" if not ads else "some" if ads < MANY_TRADE_ADS else "many"
    return traits


class RolimonsProfiles:
    """
    Rolimons player pages, looked up at most Max Profile Lookups Per Minute
    (so Rolimons isn't spammed) and kept for Profile Cache Days. Over the
    limit, a trader is judged without one.
    """

    def __init__(self, request_handler, clock=time.time):
        self.request_handler = request_handler
        self.clock = clock
        self.cache = {}  # user id -> (looked up at, profile or None)
        self.recent = collections.deque()  # times of the last minute's lookups
        self.lock = threading.Lock()

    def get(self, user_id, settings) -> dict | None:
        user_id = int(user_id)
        now = self.clock()
        with self.lock:
            cached = self.cache.get(user_id)
            if cached and now - cached[0] < settings["Profile_Cache_Days"] * SECONDS_PER_DAY:
                return cached[1]
            while self.recent and now - self.recent[0] >= 60:
                self.recent.popleft()
            if len(self.recent) >= settings["Max_Profile_Lookups_Per_Minute"]:
                return None
            self.recent.append(now)
        try:
            page = self.request_handler.requestAPI(PROFILE_URL.format(user_id))
            profile = parse_profile(page.text)
        except (TradebotError, AttributeError) as e:
            log(f"[PARTNERS] Couldn't load {user_id}'s Rolimons profile: {e}", dontPrint=True)
            return None
        if profile is None:
            log("[PARTNERS] Rolimons player page format changed, can't read profiles", severityNum=2)
        with self.lock:
            self.cache[user_id] = (now, profile)
        return profile


def ad_request(ad) -> dict:
    """
    What a Rolimons trade ad says: {"items": item ids they ask for ("1:123"),
    "tags": ["upgrade", ...], "offer": item ids they put up for trade,
    "at": when it was posted}. ad: [ad id, posted at, user id, username,
    offer, request].
    """
    def ids(side):
        return [f"1:{i}" for i in (side or {}).get("items") or [] if str(i).isdigit()]

    offer = ad[4] if len(ad) > 4 and isinstance(ad[4], dict) else {}
    request = ad[5] if len(ad) > 5 and isinstance(ad[5], dict) else {}
    tags = [
        AD_TAG_NAMES.get(t, str(t)) if isinstance(t, int) else str(t).lower()
        for t in request.get("tags") or []
        if t
    ]
    posted = ad[1] if len(ad) > 1 and isinstance(ad[1], (int, float)) else None
    return {"items": ids(request), "tags": tags, "offer": ids(offer), "at": posted}


def ad_match(trade: dict, ad: dict, view: dict | None = None) -> str:
    """
    How a trade fits the trader's latest trade ad:
      match     we give an item they ask for, or take one they offer
      tag       it's what their tags ask for: upgrade / downgrade (by item
                count), robux, rap (they only get RAP items), demand
      no_match  neither
    """
    they_get = set(trade.get("self_side_item_ids") or ())
    they_give = set(trade.get("their_side_item_ids") or ())
    if they_get & set(ad.get("items") or ()) or they_give & set(ad.get("offer") or ()):
        return "match"
    view = view or trade_view(trade)
    tags = set(ad.get("tags") or ())
    if (
        ("upgrade" in tags and view["items"] > 0)
        or ("downgrade" in tags and view["items"] < 0)
        or ("robux" in tags and trade.get("self_robux"))
        or ("rap" in tags and not trade.get("self_value") and trade.get("self_overall_value"))
        or ("demand" in tags and view["demand"] > 0)
    ):
        return "tag"
    return "no_match"


class AdMemory:
    """
    Each poster's latest Rolimons trade ad, from the recent ads feed (one
    call for everyone, never one per player), kept for Remember Trade Ads
    Hours.
    """

    def __init__(self, clock=time.time):
        self.clock = clock
        self.ads = {}  # user id -> ad_request(...) of their latest ad
        self.read_at = 0.0

    def due(self, seconds) -> bool:
        return self.clock() - self.read_at >= seconds

    def update(self, ads):
        """ads: the feed, newest first."""
        self.read_at = self.clock()
        for ad in reversed(ads):  # newest last, so it wins
            self.ads[int(ad[2])] = ad_request(ad)

    def get(self, user_id, hours) -> dict | None:
        ad = self.ads.get(int(user_id))
        if not ad or not hours:
            return None
        posted = ad.get("at") or self.read_at
        return ad if self.clock() - posted <= hours * 3600 else None


class Handoff:
    """
    Traders an account couldn't trade with (no trade passed, or its round
    ended first), passed on so every account gets a go at them, like a
    spider crawling through traders. One leaves once a trade is sent to
    them, every account tried, or after HANDOFF_HOURS.
    """

    def __init__(self, hours=HANDOFF_HOURS, clock=time.time):
        self.seconds = hours * 3600
        self.clock = clock
        self.traders = {}  # trader -> {"at", "tried": account ids, "info"}
        self._lock = threading.Lock()

    def add(self, trader, info=None, tried_by=None):
        """
        Passes the trader on. info: where they came from (Doggo.trader_info).
        tried_by: the account that couldn't trade with them.
        """
        with self._lock:
            entry = self.traders.setdefault(
                int(trader), {"at": self.clock(), "tried": set(), "info": dict(info or {})}
            )
            if tried_by is not None:
                entry["tried"].add(tried_by)

    def take(self, account_id, everyone=(), skip=(), limit=20) -> dict:
        """
        Up to limit traders this account hasn't tried, latest first: trader
        -> info. everyone: ids of the accounts still trading (traders they
        all tried are dropped). skip: traders this account can't have.
        """
        now = self.clock()
        with self._lock:
            for trader, entry in list(self.traders.items()):
                if now - entry["at"] >= self.seconds or (
                    everyone and set(everyone) <= entry["tried"]
                ):
                    del self.traders[trader]
            ready = sorted(
                (
                    (trader, entry)
                    for trader, entry in self.traders.items()
                    if account_id not in entry["tried"] and trader not in skip
                ),
                key=lambda pair: -pair[1]["at"],
            )[:limit]
            return {trader: dict(entry["info"]) for trader, entry in ready}

    def drop(self, trader):
        """A trade was sent to them, or no account can trade with them."""
        with self._lock:
            self.traders.pop(int(trader), None)

    def __len__(self):
        return len(self.traders)


class Claims:
    """
    Which account is busy with which trader. The accounts trade at the same
    time, so two of them never work on (or send a trade to) one player at once.
    """

    def __init__(self, minutes=CLAIM_MINUTES, clock=time.time):
        self.seconds = minutes * 60
        self.clock = clock
        self.holders = {}  # trader -> (account id, claimed at)
        self._lock = threading.Lock()

    def _held_by_another(self, trader, account_id, now) -> bool:
        holder = self.holders.get(int(trader))
        return bool(holder) and holder[0] != account_id and now - holder[1] < self.seconds

    def claim(self, trader, account_id) -> bool:
        """True if the account has the trader now, False if another one does."""
        now = self.clock()
        with self._lock:
            if self._held_by_another(trader, account_id, now):
                return False
            self.holders[int(trader)] = (account_id, now)
            return True

    def held_by_others(self, account_id) -> set:
        now = self.clock()
        with self._lock:
            return {t for t in self.holders if self._held_by_another(t, account_id, now)}

    def release(self, trader, account_id):
        with self._lock:
            holder = self.holders.get(int(trader))
            if holder and holder[0] == account_id:
                del self.holders[int(trader)]


def ad_pick(tags) -> str | None:
    """The Pick Trade By for an ad's upgrade / downgrade tag, else None."""
    for tag in tags:
        pick = AD_TAG_PICKS.get(tag)
        if pick:
            return pick
    return None
