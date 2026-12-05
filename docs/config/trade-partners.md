# [Trade Partners]

An account can only send about 100 trades a day. `[Trade Partners]` decides who gets them.

The bot remembers every trade it sends and what became of it (accepted, declined, expired, countered) in `trade_partners.json`, and learns from that. Results are read from your inactive trades when each account starts a trading round.

## Cooldowns

| Setting | What it does |
|---|---|
| `Default Cooldown Days` | Days before a trader gets another trade, for any trade without a known result: still open, one they sent you, or sent before the bot remembered results. |
| `Declined Cooldown Days` | After they declined our trade. |
| `Expired Cooldown Days` | After our trade expired. They probably never saw it, so this can be short. |
| `Accepted Cooldown Days` | After they accepted. Good partners can come back sooner. |
| `Max Declines` | Never send to a trader again after this many declines (last 90 days). `None` = no limit. |

Cooldowns count from when the trade was sent.

## Who's active

| Setting | What it does |
|---|---|
| `Prefer Online` | Traders online right now (Roblox presence) get a trade first. |
| `Max Items On Hold` | Skip traders with more items on hold (just bought or traded for) than this. `None` = off. |

## Rolimons profile

`Check Rolimons Profile` reads each trader's Rolimons player page before trading them: their last Roblox activity, their daily value graph, how many trade ads they've posted, and their wishlist and NFT list. Only traders who passed everything else are looked up, so Rolimons isn't hit for every owner.

| Setting | What it does |
|---|---|
| `Max Profile Lookups Per Minute` | At most this many pages a minute. Over it, a trader is judged without a profile (the filters below pass them). |
| `Profile Cache Days` | Each page is reused this long. |
| `Max Days Offline` | Skip traders last seen on Roblox longer ago than this. |
| `Min Active Days` | Skip traders whose item count didn't change on at least this many of the last 30 days. |
| `Min Value Growth` / `Max Value Growth` | Skip traders whose value changed less / more than this over 30 days (`0.2` = +20%, `-0.2` = -20%). |
| `Use Wishlist` | Never ask for items on their NFT list, and give them items on their wishlist when such a trade passes your config. |

Their activity (none / some / high), value growth (down / flat / up) and how many trade ads they've posted (none / some / 20+) are also learned like online / offline: once results come in, traders whose profile looks like the ones who accepted get a higher accept chance in `Compare Traders`. Each round logs the accept rates:

```
[PARTNERS] myaccount accepts by Rolimons profile: activity high 9/40, activity none 0/25, growth up 2/30, ...
```

## Picking who gets the trade

| Setting | What it does |
|---|---|
| `Compare Traders` | Make a trade for this many traders, then send only the best. The rest wait for the next comparison (up to 30 minutes). `1` = send to every trader a trade is found for. |
| `Compare By` | `likely_profit` (chance × profit), `accept_chance` (most likely to be accepted, then most profit) or `profit`. |
| `Learn Items` | Scan owners of items whose owners accept more often. |

Accept chance comes from results: how often traders from the same place (trade ads, each scanned item) accepted, whether they were online, and whether this trader accepted before. Until results come in, every trader looks the same, so the first days behave like before. Each account logs its accept rate per source when it starts a round:

```
[PARTNERS] myaccount: ads 6/40 accepted, owners 4/120 accepted
```

## How much they'll lose and still accept

Your trades win you value, so to the trader they usually show a loss on Rolimons. How big a loss they'll accept is learned from results: every sent trade remembers how it looked to them (their Rolimons value and RAP gain or loss, demand gained or lost, upgrade or downgrade), and each new trade's accept chance uses how often trades that looked like it were accepted.

What matters most is their better view: Rolimons value or RAP, whichever looks better to them. Value traders look at value, RAP traders at RAP, so a trade that takes their valued item for RAP items at even RAP can still get accepted. In past webhook history, 16 of 24 accepted outbounds looked even or better to the trader on one of the two, and their Overall loss was usually under 10% (median 6%).

Before results come in, the accept chance starts from that: even on value or RAP is best, and a bigger Overall loss is worse. Results replace that guess as they come in. Each round logs the curve by their better view:

```
[PARTNERS] myaccount accepts by how the trade looked to them (their better of Rolimons value and RAP): even 14/90, -2-5% 6/110, -5-10% 3/120, -10%+ 0/40
```

With [Pick Trade By](filtering-generated-trades.md) = `highest_likely_profit`, each trader gets the trade with the most accept chance × profit out of every trade that passes, instead of the greediest one. `highest_accept_chance` favours accepts even more: the most likely trade that still passes `[Profit]`.

## Trade ads

`Remember Trade Ads Hours`: the bot reads Rolimons' recent trade ads feed (one call a minute for everyone, never one per player) and remembers each poster's latest ad this long. Any trader with an ad, however they were found, then gets each trade judged against it:

| Fit | Meaning | Before results |
|---|---|---|
| match | we give an item they ask for, or take an item they offer | ×2 |
| tag | it's what their tags ask for: upgrade / downgrade, robux, rap, demand | ×1.3 |
| no match | they have an ad, but the trade ignores it | ×0.8 |

These starting numbers are a guess; results replace them. `0` = off (only traders found by [Scrape Rolimon Ads](getting-owners-of-items.md) have their ad checked).

`Match Ad Requests`: give them an item their ad asks for, and the upgrade or downgrade it asks for. If no such trade passes your config, the bot makes a normal one.

## Pacing

| Setting | What it does |
|---|---|
| `Daily Trade Limit` | Roblox's limit: trades an account can send in 24 hours. |
| `Max Trades Per Hour` | At most this many an hour. The account is paused until the next one is allowed. `None` = no limit. |
| `Limit Retry Minutes` | When Roblox refuses a trade for the daily limit and the bot can't tell when it lifts (trades sent outside the bot), it checks again after these minutes, the next one each refusal in a row (the last repeats). A sent trade starts over. Default `5, 30, 60, 120`. Also editable on the dashboard's Trade limits page. |
| `Reserved Trades` | Keep this many of the day's trades for [Mass Sender](mass-sender.md) trades. |

Counters you send count toward the daily limit too.
