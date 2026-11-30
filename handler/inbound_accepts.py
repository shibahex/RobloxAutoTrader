"""
Remembers the inbound trades each account accepted and the overall value
they won, so the web page counts them in value made (trade_partners.json
only has the trades the bot sent). Saved in inbound_accepts.json.
"""

import json
import os
import threading
import time

from handler.trade_partners import KEEP_DAYS, SECONDS_PER_DAY

FILE = "inbound_accepts.json"


class InboundAccepts:
    """
    {trade id: {"trader", "at", "profit"}}, kept per account like
    CounterHistory. path None = kept in memory only (tests).
    """

    _lock = threading.Lock()

    def __init__(self, path=FILE, account_id="", clock=time.time):
        self.path = path
        self.account = str(account_id)
        self.clock = clock
        self.data = self._load()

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
        with self._lock:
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

    def record(self, trade_id, trader, profit):
        """An inbound Roblox completed after we accepted it. profit: overall value won."""
        cutoff = self.clock() - KEEP_DAYS * SECONDS_PER_DAY
        self.data = {t: e for t, e in self.data.items() if e.get("at", 0) >= cutoff}
        self.data[str(trade_id)] = {
            "trader": int(trader),
            "at": self.clock(),
            "profit": int(profit),
        }
        self._save()
