# Must run first: fixes for the packaged build (see handler/startup.py)
import handler.startup  # noqa: F401
import re
import time
import traceback
from rolimons_api import RolimonAPI
from roblox_api import RobloxAPI
from trade_algorithm import trade_lines
import threading
from datetime import datetime
from handler.handle_json import JsonHandler, clock
from account_manager import AccountManager
import config_manager
from handler.account_settings import HandleConfigs
import sys
from handler.handle_logs import log
from handler.handle_cli import Terminal
from handler.handle_discord import DiscordHandler
from handler import exceptions_types
from handler.handle_trade_ads import TradeAdPoster, recent_ads
from handler.trade_partners import (
    SECONDS_PER_DAY,
    AdMemory,
    Claims,
    Handoff,
    RolimonsProfiles,
    ad_match,
    ad_pick,
    fetch_presence,
    online_first,
    profile_skip_reason,
    profile_traits,
    trade_score,
)
from handler.handle_config import ConfigHandler, item_number
from handler.rolimons_login import rolimons_login
from version import full_version
from handler import update_check


"""
    Ideas not done yet:
    - if an account has no valued items, switch it to rap_config.cfg
    - scan owners' inventories on more than one thread
    - post Rolimons / Discord trade ads to get more inbounds to counter
    - don't keep countering trades from the same person
"""


# Started by the web page (tradebot-site): trade right away, no menu, never
# wait for Enter (nobody is at the keyboard)
HEADLESS = "--trade" in sys.argv

# Traders waiting with their inventory loaded; owner scans pause above this
MAX_QUEUED_TRADERS = 20
# How often Rolimons' recent trade ads are read for new traders
AD_SCRAPE_SECONDS = 60
# Traders handed over from another account, queued at a time
HANDOFF_BATCH = 20
# [Mass Sender] Only Mass Send: how long an account waits once it's done
MASS_DONE_PAUSE_HOURS = 1
# Roblox's trade limit: this many trades (counters don't count) per 24 hour
# window, the window starting at the first trade after the last one ran out.
# A refused account waits until its window ends, plus a minute.
TRADE_LIMIT = 100
LIMIT_MARGIN_SECONDS = 60
# When the send history can't say when the limit lifts (trades sent outside
# the bot, or still refused once the window ended), it tries again after
# [Trade Partners] Limit Retry Minutes, longer each refusal in a row (the
# last repeats); a sent trade starts over.
# [Trade Partners] Compare Traders: a waiting trade older than this is dropped
COMPARE_MAX_SECONDS = 1800
# A paused account checks again this often (the pause can be cleared by hand)
PAUSE_CHECK_SECONDS = 600
# An account whose round couldn't start (inventory or Premium check failed)
# tries again after this long
RETRY_ROUND_SECONDS = 60
# Pause reasons for an account that can't trade at all: it can't accept,
# counter or decline inbounds either, so their passes are skipped
NO_PREMIUM = "doesn't have Premium"
CANT_TRADE = "can't trade (Roblox says so)"
CANT_TRADE_PAUSES = (NO_PREMIUM, CANT_TRADE)

def partner_settings(account) -> dict:
    """[Trade Partners] settings of an account (the defaults if it has none)."""
    return (
        getattr(getattr(account, "config", None), "trade_partners", None)
        or ConfigHandler.TRADE_PARTNERS_DEFAULTS
    )


class Doggo:
    def __init__(self):
        """
        Store all the variables that will be used across doggo class
        """
        # Each trade ad poster's latest ad ([Trade Partners])
        self.ad_memory = AdMemory()
        # Traders one account couldn't trade with, for the others to try
        self.handoff = Handoff()
        # Which account is busy with which trader (the accounts trade at once)
        self.claims = Claims()
        self.cli = Terminal()
        self.json = JsonHandler(filename="cookies.json")
        self.rolimons = RolimonAPI()
        # [Trade Partners] Check Rolimons Profile: shared by every account
        self.profiles = RolimonsProfiles(self.rolimons.rolimon_parser)

        self.account_configs = HandleConfigs()
        self.discord_webhook = DiscordHandler()

        # Accounts turned off this session (expired cookie, etc.), by id()
        self.disabled_accounts = set()

        # Time Stamps for Routines
        self.last_updated_rolimons = time.time()
        self.last_checked_trades = time.time()

    def main(self):
        """
        A loop that runs the Menu and clears the console
        """
        update_check.check_in_background()
        while True:
            self.cli.clear_console()
            self.display_main_menu()

    def display_main_menu(self):
        """
        CLI Menu that has a bunch of options and handles the selected answer
        """
        options = (
            (1, "Account Manager"),
            (2, "Config Manager"),
            (3, "Execute Trader"),
        )
        log(f"[BOT] Version {full_version()}")
        update_check.wait(3)
        if update_check.message:
            log(update_check.message, severityNum=1)
        self.cli.print_menu("Main Menu", options)
        try:
            answer = int(self.cli.input_prompt("Enter Option"))
        except ValueError:
            self.cli.print_error("Invalid input. Please enter a number.")
            return

        try:
            self.handle_menu_selection(answer)
        except exceptions_types.TradebotError as e:
            self.cli.print_error(f"{type(e).__name__}: {e}")
            input("Press enter to go back to the menu.")

    def handle_menu_selection(self, selection):
        """
        Matches Selection to the function
        """
        match selection:
            case 1:
                AccountManager().main()
            case 2:
                # Trade Manager functionality can be implemented here
                config_manager.AccountSettings()
                pass
            case 3:
                self.start_trader()

    # ------------------------------------------------------------------
    # Error handling helpers
    # ------------------------------------------------------------------

    def report_error(self, title: str, error: BaseException, with_traceback=False):
        """Logs an error and posts it to the optional Error Webhook."""
        details = f"{type(error).__name__}: {error}"
        if with_traceback:
            details += "\n" + "".join(
                traceback.format_exception(type(error), error, error.__traceback__)
            )
        log(f"[BOT] {title}: {details}", severityNum=4 if with_traceback else 3)
        settings = self.rolimons.config.discord_settings
        if settings.get("Hide_Username", True):
            title, details = self.hide_usernames(title), self.hide_usernames(details)
        self.discord_webhook.send_error(
            settings.get("Error_Webhook"), title, f"```{details[-3900:]}```"
        )

    def hide_usernames(self, text: str) -> str:
        """Swaps each account's username for 'account N' (its Account Manager number)."""
        try:
            accounts = self.json.read_data().get("roblox_accounts", [])
        except Exception:  # an error report must never fail
            return text
        names = [(n, str(a.get("username") or "")) for n, a in enumerate(accounts, 1)]
        # Longest first, so a name inside another name can't break it
        for n, name in sorted(names, key=lambda item: -len(item[1])):
            if len(name) >= 3:
                text = re.sub(re.escape(name), f"account {n}", text, flags=re.I)
        return text

    def disable_account(self, account, error: BaseException):
        """Stops using an account for this session, e.g. when its cookie expires."""
        name = getattr(account, "username", "unknown account")
        self.disabled_accounts.add(id(account))
        self.report_error(
            f"{name} disabled: re-add the account in Account Manager", error
        )

    def is_disabled(self, account) -> bool:
        return id(account) in self.disabled_accounts

    def run_safely(self, name, target, *args, restart_delay=30, stop_event=None):
        """
        Thread safety net: runs target, and if it crashes, logs the full error
        and restarts it so one bad response can't silently kill a thread.
        """
        while True:
            try:
                target(*args)
                return
            except Exception as e:
                self.report_error(f"{name} thread crashed, restarting", e, True)
            if stop_event is not None and stop_event.is_set():
                return
            time.sleep(restart_delay)

    def start_thread(self, name, target, *args, stop_event=None):
        thread = threading.Thread(
            target=self.run_safely,
            args=(name, target, *args),
            kwargs={"stop_event": stop_event},
            name=name,
            daemon=True,
        )
        thread.start()
        return thread

    # ------------------------------------------------------------------
    # Threads
    # ------------------------------------------------------------------

    def queue_traders(self, roblox_account: RobloxAPI, stop_event: threading.Event):
        """
        This Should be ran in a thread and can be called to stop at any time.
        It uses the roblox account to scrape Roblox Owner API and checks if they arent in the cache
        It also checks if you can trade  with them and adds them into the account's user_queue
        """
        def wait_for_room() -> bool:
            """Waits while the queue is full. False = the bot is stopping."""
            while len(roblox_account.user_queue) > MAX_QUEUED_TRADERS:
                if stop_event.wait(5):
                    return False
            return not stop_event.is_set()

        while not stop_event.is_set() and not self.is_disabled(roblox_account):
            if not wait_for_room():
                return

            # Traders another account couldn't trade with come first
            handed = self.handoff.take(
                roblox_account.account_id,
                everyone=self.active_account_ids(),
                skip=roblox_account.all_cached_traders
                | self.claims.held_by_others(roblox_account.account_id),
                limit=HANDOFF_BATCH,
            )
            owners, source = list(handed), "handoff"
            if owners:
                log(
                    f"[PARTNERS] {roblox_account.username}: trying {len(owners)} trader(s) "
                    "another account couldn't trade with"
                )
            if not owners and roblox_account.config.scan_items.get("Scrape_Rolimon_Ads") is True:
                owners = self.ad_traders(roblox_account)
                source = "ads"
                if not owners:
                    # Nobody new posted an ad: wait for more
                    if stop_event.wait(AD_SCRAPE_SECONDS):
                        return
                    continue
            elif not owners:
                owners = self.owners_to_scan(roblox_account)
                if owners is None:
                    continue
                if owners is False:
                    return
                source = roblox_account.scan_source

            partners = partner_settings(roblox_account)
            if source != "ads":
                self.remember_ads(partners)
            online = {}
            if partners["Prefer_Online"]:
                online = fetch_presence(roblox_account.request_handler, owners)
                owners = online_first(owners, online)

            for owner in owners:
                # A page can hold many owners: load their inventories only as
                # the queue has room, so they're fresh when traded with
                if not wait_for_room():
                    return
                if int(owner) in roblox_account.all_cached_traders:
                    if roblox_account.config.debug["show_scanning_users"]:
                        log("[OWNERS] Already traded with this player, skipping", dontPrint=True)
                    continue
                # Another account is busy with them (it hands them over if it
                # can't trade with them)
                if not self.claims.claim(owner, roblox_account.account_id):
                    continue

                roblox_account.all_cached_traders.add(owner)
                queued = None
                try:
                    # Handed over: where they were found in the first place
                    found = (handed.get(owner) or {}).get("source") or source
                    queued = self.load_trader(
                        roblox_account, owner, found, partners, online.get(int(owner)), stop_event
                    )
                finally:
                    if not queued:
                        self.claims.release(owner, roblox_account.account_id)
                if queued is None:
                    return

    def load_trader(self, roblox_account, owner, source, partners, online, stop_event):
        """
        Loads a trader's inventory and queues them for this account if they
        pass. Returns True if queued, False if skipped, None if the scan has
        to stop (the round ended or the account was disabled).
        """
        try:
            if not roblox_account.check_can_trade(owner):
                self.screen_out(owner)
                return False
            if roblox_account.config.debug["show_scanning_users"]:
                log(f"[OWNERS] {owner} has trades on, checking their inventory", dontPrint=True)

            inventory = roblox_account.fetch_inventory(
                owner,
                max_worth=roblox_account.config.filter_users.get("Maximum_Total_Value"),
                max_on_hold=partners["Max_Items_On_Hold"],
                reuse=True,
            )
        except exceptions_types.CookieInvalid as e:
            self.disable_account(roblox_account, e)
            return None
        except exceptions_types.InventoryUnavailable as e:
            log(f"Skipping {owner}: {e.cause}", dontPrint=True)
            self.screen_out(owner)
            return False
        except exceptions_types.TradebotError as e:
            log(f"[OWNERS] Skipping {owner}: {e}", severityNum=2, dontPrint=True)
            return False
        finally:
            time.sleep(0.15)

        if not inventory:
            log(f"[OWNERS] {owner} has no tradeable items, skipping", dontPrint=True)
            self.screen_out(owner)
            return False

        if roblox_account.config.debug["show_scanning_users"]:
            log(f"[OWNERS] Loaded {owner}'s inventory", dontPrint=True)

        # The round may have ended while we were fetching; this inventory
        # was screened for this account, so don't queue it for the next round
        if stop_event.is_set():
            return None
        # A bundle reseller: the listing has no date and can be years old,
        # so they need one of their other limiteds from the last Recent
        # Owner Days. Checked late: it costs Roblox requests
        if str(source).startswith("owners:2:"):
            days = roblox_account.config.scan_items.get("Recent_Owner_Days") or 7
            try:
                recent = roblox_account.got_limited_recently(owner, inventory, days)
            except exceptions_types.CookieInvalid as e:
                self.disable_account(roblox_account, e)
                return None
            if not recent:
                log(
                    f"[OWNERS] Skipping {owner}: bundle reseller who got none of their "
                    f"limiteds in the last {days:g} days (Recent Owner Days)"
                    if recent is False
                    else f"[OWNERS] Skipping {owner}: couldn't read when they got their items",
                    dontPrint=True,
                )
                self.screen_out(owner)
                return False
        # Looked up last, so only traders who passed everything else
        # cost a Rolimons request
        profile = None
        if partners["Check_Rolimons_Profile"]:
            profile = self.profiles.get(owner, partners)
            why = profile_skip_reason(profile, partners, posting_ads=source == "ads")
            if why:
                log(f"[PARTNERS] Skipping {owner}: {why}", dontPrint=True)
                return False
        roblox_account.trader_info[owner] = {
            "source": source,
            "online": online,
            "ad": self.ad_memory.get(owner, partners["Remember_Trade_Ads_Hours"])
            or (self.ad_memory.get(owner, 1) if source == "ads" else None),
            "profile": profile,
        }
        roblox_account.user_queue[owner] = inventory
        return True

    def owners_to_scan(self, roblox_account):
        """
        Recent owners of the next item to scan ([Finding Traders]).
        None = nothing this time (try again), False = the account was disabled.
        """
        try:
            partners = getattr(roblox_account, "partners", None)
            learn = {}
            if partners is not None and partner_settings(roblox_account)["Learn_Items"]:
                # [Trade Partners] Learn Items: owners of items that led to
                # accepted trades are scanned more often
                learn["weight"] = partners.item_weight
            random_item = self.rolimons.return_item_to_scan(
                skip=roblox_account.owner_pages().done_items(),
                **learn,
            )
        except exceptions_types.NoItemsToScan as e:
            log(f"[OWNERS] {e}", severityNum=3)
            time.sleep(60)
            return None
        except exceptions_types.RolimonsError as e:
            log(f"[ROLIMONS] Waiting for Rolimons data: {e}", severityNum=2)
            time.sleep(30)
            return None

        roblox_account.scan_source = f"owners:{random_item.get('item_id')}"
        owners = []
        try:
            active_traders_response = roblox_account.get_active_traders(
                random_item, owners
            )
        except exceptions_types.CookieInvalid as e:
            self.disable_account(roblox_account, e)
            return False
        if active_traders_response is None:
            return None

        if roblox_account.config.debug["show_scanning_users"]:
            log(f"[OWNERS] Found {len(owners)} new owners: {owners}")
        return owners

    def traded_elsewhere(self, account) -> set:
        """
        Players our other accounts traded with recently: their recent trades
        and [Trade Partners] cooldowns. They're skipped, so one player doesn't
        get a trade from every account.
        """
        taken = set()
        for other in getattr(self, "roblox_accounts", ()):
            if other is account:
                continue
            taken |= getattr(other, "recent_traders", set())
            partners = getattr(other, "partners", None)
            if partners is not None:
                taken |= partners.on_cooldown()
        return taken

    def active_account_ids(self) -> list:
        return [
            a.account_id for a in getattr(self, "roblox_accounts", ()) if not self.is_disabled(a)
        ]

    def screen_out(self, player):
        """
        A player who can't get a trade (trades off, nothing to trade): no
        other account would do better, so they're not handed over.
        """
        self.handoff.drop(player)

    def hand_off_leftovers(self, account, waiting):
        """Traders the round ended before trying: any account can have them now."""
        for trader in list(account.user_queue):
            self.handoff.add(trader, account.trader_info.get(trader))
            self.claims.release(trader, account.account_id)
        for prepared in waiting:
            trade = prepared["trade"]
            self.handoff.add(
                prepared["trader"], {"source": trade.get("source"), "online": trade.get("online")}
            )
            self.claims.release(prepared["trader"], account.account_id)

    def ad_traders(self, roblox_account) -> list:
        """
        [Finding Traders] Scrape Rolimon Ads: people who just posted a Rolimons
        trade ad (they're trading right now), minus ones already tried.
        """
        try:
            ads = recent_ads()
        except exceptions_types.TradebotError as e:
            log(f"[OWNERS] Couldn't read Rolimons trade ads: {e}", severityNum=2)
            return []
        traders = list(dict.fromkeys(int(ad[2]) for ad in ads))
        self.ad_memory.update(ads)
        new = [t for t in traders if t not in roblox_account.all_cached_traders]
        if roblox_account.config.debug["show_scanning_users"]:
            log(f"[OWNERS] {len(new)} new traders from Rolimons trade ads: {new}")
        return new

    def remember_ads(self, partners):
        """
        [Trade Partners] Remember Trade Ads Hours: reads the recent trade ads
        feed (at most once a minute, one call for everyone) so any trader's
        latest ad can be checked, however they were found.
        """
        if not partners["Remember_Trade_Ads_Hours"] or not self.ad_memory.due(AD_SCRAPE_SECONDS):
            return
        try:
            self.ad_memory.update(recent_ads())
        except exceptions_types.TradebotError as e:
            self.ad_memory.read_at = time.time()  # don't retry every trader
            log(f"[PARTNERS] Couldn't read Rolimons trade ads: {e}", dontPrint=True)

    def merge_lists(self, list1, list2):
        # Use set to merge and remove duplicates
        return list(set(list1) | set(list2))

    def update_data_thread(self, roblox_accounts=()):
        """
        Updates the table self.rolimons.data whenever rolimons updates.
        If Rolimons is down the old data is kept.
        After each update, re-prices every account's saved outbounds so a
        value drop is caught within ~2 minutes instead of the 30 minute check.
        """
        while True:
            try:
                self.rolimons.update_data()
                self.last_updated_rolimons = time.time()
                self.recheck_outbounds(roblox_accounts)
            except exceptions_types.RolimonsError as e:
                log(f"[ROLIMONS] Update failed, keeping old data: {e}", severityNum=2)
            time.sleep(120)

    def recheck_outbounds(self, roblox_accounts):
        """No Roblox calls unless a trade has to be declined."""
        for account in roblox_accounts:
            if (
                self.is_disabled(account)
                or account.config.debug["dont_check_outbounds"]
            ):
                continue
            try:
                declined = account.recheck_cached_outbounds()
                if declined:
                    log(
                        f"[OUTBOUND] {account.username}: cancelled {declined} after a price change"
                    )
            except exceptions_types.CookieInvalid as e:
                self.disable_account(account, e)
            except exceptions_types.TradebotError as e:
                log(
                    f"[OUTBOUND] Recheck failed for {account.username}: {e}",
                    severityNum=2,
                )

    def check_outbound_thread(self, roblox_accounts):
        def check_oubounds():
            for account in roblox_accounts:
                if self.is_disabled(account):
                    continue
                try:
                    if not account.config.debug["dont_check_outbounds"]:
                        log("[OUTBOUND] Started checking the trades you sent")
                        account.outbound_api_checker()
                    account.check_completeds()
                except exceptions_types.CookieInvalid as e:
                    self.disable_account(account, e)
                except exceptions_types.TradebotError as e:
                    log(
                        f"[OUTBOUND] Check failed for {account.username}, trying again next round: {e}",
                        severityNum=2,
                    )

        check_oubounds()
        self.last_checked_trades = time.time()

        while True:
            if time.time() - self.last_checked_trades >= 1800:
                self.last_checked_trades = time.time()
                check_oubounds()
            time.sleep(5)

    def handle_inbounds_once(self, account):
        """
        One pass over an account's inbound trades: accept those that pass the
        config (if Accept Valid Trades is on), counter the rest (if Counter
        Trades is on). Does nothing in dont_send_trade test mode, or while the
        account is paused because it can't trade (no Premium).
        """
        accept = account.config.inbounds["Accept_Valid_Trades"]
        counter = account.config.inbounds["CounterTrades"]
        if account.config.debug["dont_send_trade"] or not (accept or counter):
            return None
        pause = self.json.pause_of(account.cookies[".ROBLOSECURITY"])
        if pause and pause[1] in CANT_TRADE_PAUSES:
            log(
                f"[INBOUND] Skipping {account.username}'s inbounds, it {pause[1]} "
                f"(until {clock(pause[0])})",
                dontPrint=True,
            )
            return None
        try:
            results = account.handle_inbounds(accept=accept, counter=counter)
            log(
                f"[INBOUND] {account.username}: accepted {results['accepted']}, "
                f"countered {results['countered']}, "
                f"declined {results.get('declined', 0)}, kept {results['kept']}"
            )
            return results
        except exceptions_types.TradeLimit:
            # Counters don't count toward Roblox's daily limit, so this doesn't
            # pause the account: countering just tries again next check
            log(
                f"[INBOUND] Roblox refused {account.username}'s counters for now, "
                f"trying again in {account.config.inbounds['Check_Every_Minutes']:g} min"
            )
        except exceptions_types.CookieInvalid as e:
            self.disable_account(account, e)
        except exceptions_types.TradebotError as e:
            log(f"[INBOUND] Check failed for {account.username}: {e}", severityNum=2)
        return None

    @staticmethod
    def limit_window(account) -> tuple[float, int] | None:
        """(when the account's trade limit window started, trades in it), or None."""
        partners = getattr(account, "partners", None)
        return partners.limit_window() if partners is not None else None

    def limit_wait(self, account) -> tuple[float, str]:
        """
        Seconds to wait after Roblox refused a trade for the limit, and why:
        until the window ends when the history shows it's full, otherwise
        the next of [Trade Partners] Limit Retry Minutes.
        """
        window = self.limit_window(account)
        if window and window[1] >= TRADE_LIMIT:
            start, count = window
            account.limit_refusals = 0
            seconds = start + SECONDS_PER_DAY + LIMIT_MARGIN_SECONDS - time.time()
            return max(seconds, LIMIT_MARGIN_SECONDS), f"{count} trades since {clock(datetime.fromtimestamp(start))}"
        refusals = getattr(account, "limit_refusals", 0)
        account.limit_refusals = refusals + 1
        steps = partner_settings(account).get("Limit_Retry_Minutes") or (5, 30, 60, 120)
        minutes = steps[min(refusals, len(steps) - 1)]
        sent = f"{window[1]} trades since {clock(datetime.fromtimestamp(window[0]))}" if window else "no trades in its window"
        return minutes * 60, f"{sent}, so not sure when it lifts"

    def counter_trade_thread(self, roblox_accounts):
        """Checks every account's inbound trades every Check Inbounds Every Minutes."""
        log("[INBOUND] Started checking trades people send you")
        while True:
            for account in roblox_accounts:
                if self.is_disabled(account):
                    continue
                account.reload_config_if_changed()
                interval = account.config.inbounds["Check_Every_Minutes"] * 60
                if time.time() - account.counter_timer < interval:
                    continue
                account.counter_timer = time.time()
                self.handle_inbounds_once(account)
            time.sleep(5)

    # ------------------------------------------------------------------
    # Main trading loop
    # ------------------------------------------------------------------

    def start_trade_ads(self, roblox_accounts):
        """Starts posting Rolimons trade ads if [Trade Ads] Enabled = True."""
        config = self.rolimons.config
        if not config.trade_ads["Enabled"]:
            return
        if config.debug["dont_send_trade"]:
            log("[TRADE ADS] Not posting ads: Dont Send Trades is on (test mode)")
            return
        auto_login = config.trade_ads["Auto_Rolimons_Login"]
        if auto_login:
            for account in roblox_accounts:
                if not account.rolimons_cookie:
                    self.rolimons_login(account)
        with_cookie = [a for a in roblox_accounts if a.rolimons_cookie]
        if not with_cookie:
            log(
                "[TRADE ADS] No account is logged into Rolimons"
                + ("" if auto_login else ": turn on [Trade Ads] Auto Rolimons Login"),
                severityNum=2,
            )
            return
        poster = TradeAdPoster(
            config.trade_ads, login=self.rolimons_login if auto_login else None
        )
        self.start_thread("Trade ads", self.trade_ad_thread, poster, with_cookie)

    def rolimons_login(self, account) -> bool:
        """Logs the account into Rolimons with its Roblox cookie and saves the cookie."""
        try:
            cookie = rolimons_login(account.request_handler, account.account_id)
        except exceptions_types.TradebotError as e:
            log(
                f"[TRADE ADS] Couldn't log {account.username} into Rolimons: {e}",
                severityNum=2,
            )
            return False
        account.rolimons_cookie = cookie
        try:
            self.json.save_rolimons_cookie_for(account.account_id, cookie)
        except exceptions_types.TradebotError as e:
            log(f"[TRADE ADS] Couldn't save the Rolimons cookie: {e}", severityNum=2)
        log(f"[TRADE ADS] Logged {account.username} into Rolimons")
        return True

    def trade_ad_thread(self, poster, accounts):
        while True:
            poster.run_once([a for a in accounts if not self.is_disabled(a)])
            time.sleep(60)

    def open_account_manager_for_setup(self):
        """No usable accounts: explain why and open the Account Manager."""
        saved = self.json.read_data().get("roblox_accounts", [])
        if not saved:
            reason = "No accounts added yet."
            hint = "Use option 1 (Firefox) or 2 (Manual) to add an account."
        elif not any(a.get("use_account") for a in saved):
            reason = f"All {len(saved)} saved account(s) are turned off."
            hint = "Use option 4 to turn one on, or 1 / 2 to add another account."
        else:
            reason = "None of your enabled accounts could log in (cookie expired?)."
            hint = "Use option 1 (Firefox) or 2 (Manual) to add the account again."
        if HEADLESS:
            log(f"[BOT] {reason} Add or turn on an account in the web page.", severityNum=3)
            return
        self.cli.print_error(f"{reason}\nOpening the Account Manager: {hint}")
        input("Press enter to continue.")
        AccountManager().main()

    def start_trader(self):
        """
        Starts every account trading at the same time, each on its own thread
        (account_thread), plus the shared threads. Returns once every account
        is disabled.
        """
        roblox_accounts = self.load_roblox_accounts()
        if not roblox_accounts:
            self.open_account_manager_for_setup()
            return
        # For traded_elsewhere
        self.roblox_accounts = roblox_accounts

        self.start_thread(
            "Outbound checker", self.check_outbound_thread, roblox_accounts
        )
        self.start_thread("Inbound trades", self.counter_trade_thread, roblox_accounts)
        self.start_thread("Rolimons updater", self.update_data_thread, roblox_accounts)
        self.start_trade_ads(roblox_accounts)

        time.sleep(1)
        for account in roblox_accounts:
            self.start_thread(f"Trading ({account.username})", self.account_thread, account)
        while any(not self.is_disabled(a) for a in roblox_accounts):
            time.sleep(5)
        if HEADLESS:
            log("[BOT] Every account is disabled (expired cookies?). Stopping.", severityNum=3)
            return
        input("Every account is disabled (expired cookies?). Press enter to go back.")

    def account_thread(self, account):
        """
        Trades on one account, round after round, at the same time as the
        other accounts (they don't take turns: a turn left the others idle and
        their traders waiting). Waits out the account's pauses (trade limit,
        no items...). Ends when the account is disabled.
        """
        cookie = account.cookies[".ROBLOSECURITY"]
        told = None
        while not self.is_disabled(account):
            pause = None if account.config.debug["ignore_limit"] else self.json.pause_of(cookie)
            if pause:
                until, why = pause
                if until != told:
                    told = until
                    log(f"[TRADING] {account.username} is paused ({why}) until {clock(until)}")
                wait = (until - datetime.now()).total_seconds()
                time.sleep(min(max(wait, 1), PAUSE_CHECK_SECONDS))
                continue
            try:
                started = self.run_account_round(account)
            except exceptions_types.CookieInvalid as e:
                self.disable_account(account, e)
                return
            except exceptions_types.TradebotError as e:
                log(
                    f"[TRADING] {account.username}'s round failed, starting another soon: {e}",
                    severityNum=2,
                )
                started = False
            if not started:
                time.sleep(RETRY_ROUND_SECONDS)

    def run_account_round(self, current_account) -> bool:
        """
        One trading round for an account. Returns False if it couldn't start
        (account_thread waits a bit before the next one).
        """
        if time.time() - current_account.last_generated_csrf_timer >= 900:
            log("[REQUESTS] Refreshing CSRF token", dontPrint=True)
            current_account.request_handler.generate_csrf()
            current_account.last_generated_csrf_timer = time.time()

        current_account.last_sent_trade = time.time()
        # Settings saved while the bot runs (the web page) apply from here
        current_account.reload_config_if_changed()

        try:
            current_account.refresh_self_inventory()
        except exceptions_types.InventoryUnavailable as e:
            log(
                f"[TRADING] Couldn't load {current_account.username}'s inventory, skipping this round: {e.cause}",
                severityNum=2,
            )
            return False

        if not current_account.account_inventory:
            log(f"[TRADING] {current_account.username} has no items it can trade, pausing it for an hour")
            self.json.add_ratelimit_timestamp(
                current_account.cookies[".ROBLOSECURITY"], "had no items it can trade", hours=1
            )
            return True

        try:
            is_premium = current_account.check_premium(current_account.account_id)
        except exceptions_types.CookieInvalid:
            raise
        except exceptions_types.TradebotError as e:
            log(
                f"[TRADING] Couldn't check Premium for {current_account.username}, skipping this round: {e}",
                severityNum=2,
            )
            return False

        if not is_premium:
            log(f"[TRADING] {current_account.username} doesn't have Premium, so it can't trade. Pausing it for an hour")
            self.json.add_ratelimit_timestamp(
                current_account.cookies[".ROBLOSECURITY"], NO_PREMIUM, hours=1
            )
            return True

        current_account.get_recent_traders()
        current_account.all_cached_traders |= self.traded_elsewhere(current_account)
        log(f"[TRADING] {current_account.username}: loaded recent traders (they get skipped)")
        history = getattr(current_account, "partners", None)
        summary = history.summary() if history is not None else ""
        if summary:
            log(f"[PARTNERS] {current_account.username}: {summary}")
        traits = history.trait_summary() if history is not None else ""
        if traits:
            log(f"[PARTNERS] {current_account.username} accepts by Rolimons profile: {traits}")
        curve = history.curve_summary() if history is not None else ""
        if curve:
            log(
                f"[PARTNERS] {current_account.username} accepts by how the trade looked to "
                f"them (their better of Rolimons value and RAP): {curve}"
            )

        # [Mass Sender] goes first, then normal trading
        mass_settings = current_account.config.mass_sender
        if mass_settings.get("Enabled"):
            if self.mass_send(current_account) != "done":
                return True
            # Send To = Queue mass sends while trading normally, unless it
            # has nothing to give
            if mass_settings.get("Only_Mass_Send") and not self.queue_mass(current_account):
                # Nothing left to mass send: wait for owners to come up again
                log(
                    f"[MASS] {current_account.username} is done mass sending (Only Mass Send "
                    f"is on), pausing it for {MASS_DONE_PAUSE_HOURS:g} hour(s)"
                )
                self.json.add_ratelimit_timestamp(
                    current_account.cookies[".ROBLOSECURITY"],
                    "finished mass sending (Only Mass Send)",
                    hours=MASS_DONE_PAUSE_HOURS,
                )
                return True
        # TODO: add max days inactive in cfg and parse as arg

        # Fresh stop signal per round so the last round's scanner can't keep
        # running, and an empty queue (what's left is handed over below)
        stop = threading.Event()
        current_account.user_queue.clear()
        current_account.trader_info.clear()
        self.start_thread(
            f"Queue traders ({current_account.username})",
            self.queue_traders,
            current_account,
            stop,
            stop_event=stop,
        )

        log(f"[BOT] {current_account.username} is trading")
        waiting = []
        try:
            self.process_trades_for_account(current_account, waiting)
        finally:
            stop.set()
            self.hand_off_leftovers(current_account, waiting)
        log(f"[BOT] {current_account.username}: round over, starting a new one", dontPrint=True)
        return True

    def process_trades_for_account(self, account, waiting=None):
        """
        Generates and Starts trading for the given account.
        Returns when the account's round is over.
        CookieInvalid is raised to the caller.
        waiting: [Trade Partners] Compare Traders' trades waiting to be
        compared; the caller hands over whatever is left in it.
        """
        TradeDebugSent = 0
        waiting = [] if waiting is None else waiting
        compare = partner_settings(account)["Compare_Traders"]
        max_seconds = account.config.filter_generated["Max_Seconds_Spent_on_One_User"]
        while True:
            # Check if user queue is empty
            while not account.user_queue:
                if self.is_disabled(account):
                    return None
                if waiting:
                    # Nobody else to compare with right now: send the best
                    result = self.send_best(account, waiting)
                    if result == "stop":
                        return False
                    if result == "next_account":
                        return None
                    continue
                # The scanner can go a long time without finding anyone:
                # start a new round (fresh inventory and recent traders)
                if time.time() - account.last_sent_trade > max_seconds:
                    log(
                        f"[TRADING] No traders found for {account.username} in {max_seconds:g} seconds, moving on"
                    )
                    account.last_sent_trade = time.time()
                    return None
                time.sleep(10)

            log("[TRADING] Started trading", dontPrint=True)
            if not account.account_inventory:
                log("[DEBUG] process account inventory on hold breaking", dontPrint=True)
                return None

            # Using list() creates a copy of the keys
            for trader in list(account.user_queue.keys()):
                time_spent = time.time() - account.last_sent_trade
                if time_spent > max_seconds:
                    log(
                        f"[TRADING] No trades found for {account.username} in {max_seconds:g} seconds, moving on"
                    )
                    account.last_sent_trade = time.time()
                    return None
                log(
                    f"[TRADING] {account.username} has searched {time_spent:.0f}s for a trade", dontPrint=True)

                log(f"[TRADING] Checking trader {trader}", dontPrint=True)
                trader_inventory = account.user_queue.pop(trader, None)
                account_inventory = account.account_inventory

                if not account_inventory:
                    log(f"[TRADING] {account.username} has no items it can trade")
                    self.claims.release(trader, account.account_id)
                    return None
                if not trader_inventory:
                    self.claims.release(trader, account.account_id)
                    continue

                # [Mass Sender] Send To = Queue: try its trade on everyone first
                mass = self.queue_mass(account)
                try:
                    if compare <= 1:
                        result = self.trade_with(
                            account, trader, account_inventory, trader_inventory, mass
                        )
                    else:
                        result = self.prepare_trade(
                            account, trader, account_inventory, trader_inventory, mass
                        )
                        if not isinstance(result, str):
                            waiting.append(result)
                            result = (
                                self.send_best(account, waiting)
                                if len(waiting) >= compare
                                else "waiting"
                            )
                except exceptions_types.CookieInvalid:
                    raise
                except Exception as e:
                    # Unknown bug: report it, skip this trader, keep trading
                    self.report_error(
                        f"Unexpected error trading with {trader}", e, True
                    )
                    time.sleep(5)
                    continue
                finally:
                    # Done with them, unless their trade waits to be compared
                    if all(w["trader"] != trader for w in waiting):
                        self.claims.release(trader, account.account_id)

                if result == "stop":
                    return False
                if result == "next_account":
                    return None
                if result == "sent":
                    TradeDebugSent += 1
                    log(f"[TRADING] Trades sent this round: {TradeDebugSent}", dontPrint=True)
                if result == "no_trade" and not account.account_inventory:
                    log(
                        "[DEBUG] process account in trading inventory on hold returning", dontPrint=True)
                    return None

    def mass_send(self, account) -> str:
        """
        [Mass Sender]: sends a trade to every owner of the target items
        (mass_targets), made with the Mass Sender's gains. Send To = Queue
        sends while trading normally instead (queue_mass). Carries on where it stopped
        (across rounds and restarts); an item whose owners all had a trade
        waits Resend After Days. Returns "done", "stop" or "next_account".
        """
        settings = account.config.mass_sender
        give = self.mass_give(account)
        if settings["Always_Send"] and not give:
            log(
                f"[MASS] {account.username} has none of the Always Send items "
                "(or they're filtered out), skipping the Mass Sender",
                severityNum=2,
            )
            return "done"
        if settings.get("Send_To") == "queue":
            return "done"  # sent while trading normally (queue_mass)

        memory = account.mass_owner_pages()
        for target in self.mass_targets(settings):
            item = self.rolimons.item_data.get(f"1:{target}") or self.rolimons.item_data.get(
                f"2:{target}"
            )
            if not item:
                log(f"[MASS] {target} isn't on Rolimons, skipping it", severityNum=2)
                continue
            name = item.get("item_name") or target
            if memory.start(item["original_asset_id"]) is None:
                log(f"[MASS] Every owner of {name} already had a trade", dontPrint=True)
                continue

            log(f"[MASS] {account.username} is sending trades to owners of {name}")
            sent = tried = 0
            while memory.start(item["original_asset_id"]) is not None:
                if self.is_disabled(account):
                    return "next_account"
                owners = []
                if (
                    account.get_active_traders(
                        item, owners, every_owner=True, memory=memory
                    )
                    is None
                ):
                    break  # Roblox wouldn't list them: try again next round
                for owner in owners:
                    result = self.mass_trade_owner(account, owner, target, give)
                    if result in ("stop", "next_account"):
                        log(f"[MASS] {name}: sent {sent} trades so far, carrying on later")
                        return result
                    tried += result != "skipped"
                    sent += result == "sent"
            log(f"[MASS] {name}: done, sent {sent} trades to {tried} owners")
        return "done"

    def mass_give(self, account) -> set | None:
        """
        [Mass Sender] Always Send: the keys of this account's copies, one of
        which every mass trade gives. None = Always Send isn't set (any item).
        """
        always_send = account.config.mass_sender["Always_Send"]
        if not always_send:
            return None
        return {
            key
            for key, item in (account.account_inventory or {}).items()
            if item_number(item["item_id"]) in always_send
        }

    def mass_targets(self, settings) -> list:
        """
        The items whose owners get mass trades: Always Receive, or with Send
        To = Value Range every valued item worth Min-Max Target Value (most
        valuable first).
        """
        if settings.get("Send_To") != "value_range":
            return settings["Always_Receive"]
        low = settings.get("Min_Target_Value")
        high = settings.get("Max_Target_Value")
        in_range = [
            item
            for item in self.rolimons.item_data.values()
            if (value := item.get("rolimons_value", item.get("value")))
            and (low is None or value >= low)
            and (high is None or value <= high)
        ]
        in_range.sort(key=lambda item: item.get("rolimons_value", item.get("value")), reverse=True)
        return list(dict.fromkeys(item_number(item["item_id"]) for item in in_range))

    def queue_mass(self, account) -> dict | None:
        """
        [Mass Sender] Send To = Queue: the mass trade to try on each trader in
        the normal queue (it gives an Always Send item), or None.
        """
        settings = account.config.mass_sender
        if not (settings.get("Enabled") and settings.get("Send_To") == "queue"):
            return None
        give = self.mass_give(account)
        if not give:
            return None
        return {
            "wanted": None,
            "give": give,
            "queue": True,
            # Only Mass Send: no normal trade when the mass one doesn't pass
            "only": settings.get("Only_Mass_Send", False),
        }

    def mass_trade_owner(self, account, owner, target, give) -> str:
        """One [Mass Sender] trade to an owner of `target`. Returns like trade_with."""
        if int(owner) in account.all_cached_traders:
            return "skipped"
        account.all_cached_traders.add(owner)
        try:
            if not account.check_can_trade(owner):
                return "skipped"
            inventory = account.fetch_inventory(owner)
        except exceptions_types.CookieInvalid:
            raise
        except exceptions_types.InventoryUnavailable as e:
            log(f"[MASS] Skipping {owner}: {e.cause}", dontPrint=True)
            return "skipped"
        except exceptions_types.TradebotError as e:
            log(f"[MASS] Skipping {owner}: {e}", dontPrint=True)
            return "skipped"
        finally:
            time.sleep(0.15)

        wanted = {
            key
            for key, item in (inventory or {}).items()
            if item_number(item["item_id"]) == target
        }
        if not wanted:
            log(
                f"[MASS] Skipping {owner}: their {target} doesn't pass your [Items] "
                "filters (or they traded it away)",
                dontPrint=True,
            )
            return "skipped"
        if not account.account_inventory:
            return "next_account"
        return self.trade_with(
            account,
            owner,
            account.account_inventory,
            inventory,
            mass={"wanted": wanted, "give": give},
        )

    def trade_with(
        self, account, trader, account_inventory, trader_inventory, mass=None
    ) -> str:
        """
        Generates and sends one trade. Returns what happened:
        "sent", "no_trade", "skipped", "next_account" or "stop".
        mass: a [Mass Sender] trade, made with its gains:
        {"wanted": their keys (at least one in the trade), "give": our keys
        (at least one in the trade) or None}.
        """
        prepared = self.prepare_trade(
            account, trader, account_inventory, trader_inventory, mass
        )
        if isinstance(prepared, str):
            return prepared
        return self.send_prepared(account, prepared)

    def prepare_trade(
        self, account, trader, account_inventory, trader_inventory, mass=None
    ):
        """
        Generates the trade trade_with would send. Returns it with what's
        needed to send it, or "no_trade" / "skipped".
        """
        if mass and mass.get("queue"):
            # [Mass Sender] Send To = Queue: the mass trade first, then a
            # normal one (unless Only Mass Send)
            info = account.trader_info.get(trader)
            prepared = self.prepare_trade(
                account, trader, account_inventory, trader_inventory,
                {"wanted": None, "give": mass["give"]},
            )
            if prepared != "no_trade" or mass["only"]:
                return prepared
            if info is not None:
                account.trader_info[trader] = info
            return self.prepare_trade(account, trader, account_inventory, trader_inventory)
        if not mass:
            # [Mass Sender] Keep For Mass Trades: normal trades never give them
            account_inventory = account.normal_inventory(account_inventory)
            if not account_inventory:
                return "no_trade"
        maker = account.mass_maker if mass else account.trade_maker
        wanted = mass["wanted"] if mass else None
        give = mass.get("give") if mass else None
        partners = partner_settings(account)
        info = account.trader_info.pop(trader, None) or {}
        # Another account may have traded with them since this round started
        if int(trader) in self.traded_elsewhere(account):
            log(
                f"[PARTNERS] {account.username}: skipping {trader}, another account "
                "traded with them recently",
                dontPrint=True,
            )
            return "skipped"

        # [Trade Partners] Match Ad Requests: give them an item their ad asks
        # for, and the upgrade / downgrade it wants (if any trade passes)
        ad = info.get("ad") if partners["Match_Ad_Requests"] and not mass else None
        asked = pick = None
        if ad:
            asked = {
                key for key, item in account_inventory.items() if item["item_id"] in ad["items"]
            } or None
            pick = ad_pick(ad["tags"])

        # [Trade Partners] Use Wishlist: never ask for items on their Rolimons
        # NFT list, and give them items on their wishlist (if a trade passes)
        profile = info.get("profile")
        traits = profile_traits(profile)
        history = getattr(account, "partners", None)
        # Every passing trade gets its accept chance (Pick Trade By
        # highest_likely_profit / highest_accept_chance)
        chance = (
            history.trade_chance(
                trader, "mass" if mass else info.get("source", "unknown"),
                info.get("online"), traits, info.get("ad"),
            )
            if history is not None
            else None
        )
        if profile and partners["Use_Wishlist"] and not mass:
            if profile["nft"]:
                trader_inventory = {
                    key: item for key, item in trader_inventory.items()
                    if item["item_id"] not in profile["nft"]
                }
            wished = {
                key for key, item in account_inventory.items()
                if item["item_id"] in profile["wishlist"]
            }
            if wished:
                asked = (asked or set()) | wished

        def generate(select_by=None, give=give, wanted=wanted):
            return maker.generate_trade(
                account_inventory,
                trader_inventory,
                offered=account.offered_item_counts(),
                wanted=wanted,
                about=f"{account.username} -> {trader}: ",
                select_by=select_by,
                give=give,
                chance=chance,
            )

        log(f"[TRADING] Generating a trade for {account.username}", dontPrint=True)
        generated_trade = None
        if asked or pick:
            generated_trade = generate(pick, give=asked or give)
            if generated_trade:
                log(f"[PARTNERS] {account.username} -> {trader}: gave them an item or trade they asked for", dontPrint=True)
        if not generated_trade:
            generated_trade = generate()

        if not generated_trade:
            log(f"[TRADING] No trade generated for {account.username}", dontPrint=True)
            if not mass:
                # Another account's items may make a trade with them
                self.handoff.add(trader, info, tried_by=account.account_id)
            return "no_trade"

        if account.config.debug["trading_debug"]:
            log(f"Generated trade: {generated_trade} {account.username}", severityNum=5)

        priority = bool(mass)
        if not priority and history is not None and history.only_priority():
            log(
                f"[PARTNERS] {account.username}: the rest of today's trades are kept for "
                "mass trades (Reserved Trades), skipping this one",
                dontPrint=True,
            )
            return "skipped"
        generated_trade["source"] = "mass" if mass else info.get("source", "unknown")
        generated_trade["online"] = info.get("online")
        # How it fits their trade ad is learned per trade, like the profile
        generated_trade["traits"] = (
            {**traits, "ad": ad_match(generated_trade, info["ad"])} if info.get("ad") else traits
        )
        generated_trade["priority"] = priority
        return {
            "trader": trader,
            "trade": generated_trade,
            "generate": lambda select_by=None: generate(select_by),
            "maker": maker,
            "mass": mass,
            "account_inventory": account_inventory,
            "trader_inventory": trader_inventory,
            "at": time.time(),
        }

    def send_best(self, account, waiting: list) -> str:
        """
        [Trade Partners] Compare Traders: sends the best of the waiting
        trades (Compare By) and drops it from the list. Trades that went
        stale (old, or our items in them are gone) are dropped too.
        """
        now = time.time()
        owned = account.account_inventory or {}
        for w in list(waiting):
            if now - w["at"] >= COMPARE_MAX_SECONDS or not all(
                key in owned for key in w["trade"]["self_side"]
            ):
                waiting.remove(w)
                self.claims.release(w["trader"], account.account_id)
        if not waiting:
            return "no_trade"
        settings = partner_settings(account)

        def score(w):
            trade = w["trade"]
            chance = trade.get("accept_chance")
            if chance is None:
                chance = account.partners.accept_chance(
                    w["trader"], trade["source"], trade["online"], trade.get("traits")
                )
            return trade_score(trade, chance, settings["Compare_By"]), chance

        scored = [(score(w), w) for w in waiting]
        (best_score, chance), best = max(scored, key=lambda pair: pair[0][0])
        waiting.remove(best)
        log(
            f"[PARTNERS] {account.username}: picked {best['trader']} out of {len(scored)} "
            f"traders (accept chance {chance:.0%}, from {best['trade']['source']})",
            dontPrint=True,
        )
        try:
            return self.send_prepared(account, best)
        finally:
            self.claims.release(best["trader"], account.account_id)

    def send_prepared(self, account, prepared) -> str:
        """Sends a trade from prepare_trade. Returns like trade_with."""
        trader = prepared["trader"]
        generated_trade = prepared["trade"]
        generate = prepared["generate"]
        maker = prepared["maker"]
        mass = prepared["mass"]
        account_inventory = prepared["account_inventory"]
        trader_inventory = prepared["trader_inventory"]

        # [Trade Partners] Max Trades Per Hour
        history = getattr(account, "partners", None)
        wait = history.pace_wait() if history is not None else 0
        if wait and not account.config.debug["dont_send_trade"]:
            log(
                f"[PARTNERS] {account.username} sent its Max Trades Per Hour, "
                f"pausing it for {wait / 60:.0f} minutes"
            )
            self.json.add_ratelimit_timestamp(
                account.cookies[".ROBLOSECURITY"], "hit Max Trades Per Hour", hours=wait / 3600
            )
            return "next_account"

        if not account.config.debug["dont_send_trade"]:
            try:
                generated_trade = account.send_generated_trade(
                    trader, generated_trade, generate
                )
            except exceptions_types.TradeLimit:
                if account.config.debug["ignore_limit"]:
                    log(f"[TRADING] {account.username} hit its daily trade limit (Ignore trade limit is on, continuing)")
                    return "skipped"
                seconds, why = self.limit_wait(account)
                account.limit_hit = True
                log(f"[TRADING] {account.username} hit the trade limit ({why}), trying again in {seconds / 60:.0f} min")
                self.json.add_ratelimit_timestamp(account.cookies[".ROBLOSECURITY"], hours=seconds / 3600)
                return "stop"
            except exceptions_types.ItemsUnavailable as e:
                log(f"[TRADING] Some items in the trade are gone, reloading inventory: {e}")
                try:
                    account.refresh_self_inventory()
                except exceptions_types.InventoryUnavailable as inv_error:
                    log(f"[TRADING] Couldn't reload inventory: {inv_error.cause}", severityNum=2)
                    return "next_account"
                return "skipped"
            except exceptions_types.UserCannotTrade as e:
                if e.ours:
                    log(
                        f"[TRADING] {account.username} can't trade right now, pausing it "
                        f"for an hour: {exceptions_types.short_error(e)}",
                        severityNum=2,
                    )
                    self.json.add_ratelimit_timestamp(
                        account.cookies[".ROBLOSECURITY"], CANT_TRADE, hours=1
                    )
                    return "next_account"
                log(f"[TRADING] {trader} can't trade right now: {e}", dontPrint=True)
                return "skipped"
            except exceptions_types.TwoFactorError as e:
                self.report_error(
                    f"2FA failed on {account.username}, moving to next account", e
                )
                return "next_account"
            except exceptions_types.RateLimited as e:
                log(f"[TRADING] Sending trades is rate limited, waiting a minute: {e}", severityNum=2)
                time.sleep(60)
                return "skipped"
            except exceptions_types.CookieInvalid:
                raise
            except exceptions_types.RatioTooLow:
                return "skipped"  # send_generated_trade already logged it
            except exceptions_types.TradebotError as e:
                log(f"[TRADING] {account.username} couldn't send a trade to {trader}: {exceptions_types.short_error(e)}", severityNum=2)
                return "skipped"

        account.last_sent_trade = time.time()
        if getattr(account, "limit_hit", False):
            log(f"[TRADING] {account.username} is sending again after the trade limit")
            account.limit_hit = False
            account.limit_refusals = 0
        self.handoff.drop(trader)
        if mass:
            account.remember_mass_trade(generated_trade.get("trade_id"))

        # The trade is sent; a webhook/log problem shouldn't count as a failure
        try:
            self.log_sent_trade(
                account,
                trader,
                generated_trade,
                account_inventory,
                trader_inventory,
                maker=maker,
                mass=bool(mass),
            )
        except (exceptions_types.TradebotError, KeyError, TypeError) as e:
            log(
                f"[WEBHOOK] Trade sent to {trader}, but couldn't post the webhook: {e}",
                severityNum=2,
            )
        return "sent"

    def log_sent_trade(
        self,
        account,
        trader,
        generated_trade,
        account_inventory,
        trader_inventory,
        maker=None,
        mass=False,
    ):
        def get_duplicate_items(side: tuple, inventory: dict) -> list:
            assetids = []
            for asset_id in side:
                valid_item = inventory.get(asset_id)
                if valid_item:
                    assetids.append(valid_item["item_id"])
            return assetids

        generated_trade["self_side_item_ids"] = get_duplicate_items(
            generated_trade["self_side"], account_inventory
        )
        generated_trade["their_side_item_ids"] = get_duplicate_items(
            generated_trade["their_side"], trader_inventory
        )

        embed_fields, total_profit = self.discord_webhook.embed_fields_from_trade(
            generated_trade,
            self.rolimons.item_data,
            self.rolimons.projected_json.read_cached(),
        )
        kind = "Mass sent" if mass else "Sent"
        embed = self.discord_webhook.setup_embed(
            title=f"{kind} a trade with {total_profit} total profit",
            color=1,
            user_id=trader,
            embed_fields=embed_fields,
            footer="Frick shedletsky",
        )
        self.discord_webhook.send_webhook(
            embed, account.config.discord_settings["Send_Webhook"]
        )

        log(
            trade_lines(
                f"[MASS] {account.username} mass sent a trade to {trader}"
                if mass
                else f"[TRADING] {account.username} sent a trade to {trader}",
                embed_fields,
                total_profit,
            )
        )

    def load_roblox_accounts(self):
        """
        Returns a list of Roblox Classes that were made from the cookie json.
        Accounts that fail to load are reported and skipped.
        """
        log("[BOT] Loading accounts...")
        cookie_json = self.json.read_data()
        roblox_accounts = []

        for account in cookie_json.get("roblox_accounts", []):
            # Dont use account if its disabled
            if not account.get("use_account"):
                continue

            name = account.get("username", "unknown account")
            try:
                roblox_cookie = {".ROBLOSECURITY": account["cookie"]}
                auth_secret = account["auth_secret"]
                account["user_id"]
            except KeyError as e:
                log(
                    f"[BOT] {name} in cookies.json is missing {e}, skipping it", severityNum=3
                )
                continue

            try:
                roblox_account = RobloxAPI(
                    cookie=roblox_cookie, auth_secret=auth_secret
                )
            except exceptions_types.CookieInvalid as e:
                self.report_error(
                    f"{name}'s cookie is expired or invalid: re-add it in Account Manager",
                    e,
                )
                continue
            except exceptions_types.TradebotError as e:
                self.report_error(f"Couldn't load {name}, skipping it", e)
                continue

            # Optional, for [Trade Ads]
            roblox_account.rolimons_cookie = account.get("rolimons_cookie")

            roblox_accounts.append(roblox_account)
        return roblox_accounts


if __name__ == "__main__":
    # Used by the release build to check the program starts
    if "--version" in sys.argv:
        print(full_version())
        sys.exit(0)
    # The web page's config tester: example trades, nothing sent
    if "--sample-trades" in sys.argv:
        from handler import sample_trades

        sys.exit(sample_trades.run(sys.argv[sys.argv.index("--sample-trades") + 1:]))
    # The web page's hand-made trades: options to pick from, and sending one
    # The web page's per-account settings
    if "--account-settings" in sys.argv:
        from handler import account_page

        sys.exit(account_page.run(sys.argv[sys.argv.index("--account-settings") + 1:]))
    # The web page's Add account: log in with Firefox
    if "--browser-login" in sys.argv:
        from handler import handle_login

        sys.exit(handle_login.run())
    for flag in ("--trade-options", "--send-trade", "--trade-action"):
        if flag in sys.argv:
            from handler import manual_trades

            sys.exit(manual_trades.run(flag, sys.argv[sys.argv.index(flag) + 1:]))
    try:
        doggo = Doggo()
        if HEADLESS:
            doggo.start_trader()
        else:
            doggo.main()

    except KeyboardInterrupt:
        log("[BOT] Stopped")

    except Exception as e:
        tb = traceback.format_exc()  # Capture the full traceback
        log(f"[BOT] Crashed: {e}\n{tb}", severityNum=4)
        if not HEADLESS:
            input("Press enter to exit.")

    finally:
        sys.exit()
        quit()
