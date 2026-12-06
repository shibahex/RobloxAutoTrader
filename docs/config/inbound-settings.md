[← Config guide](README.md)

# [Inbounds]

What to do with trades people send you. Checked every `Check Every Minutes`.

| Setting | What it does |
|---|---|
| `Accept Good Trades` | Accepts trades that pass your config. Off by default. |
| `Min/Max ... Profit` | RAP, Value, Overall and Algorithm profit for inbounds, used to accept and to counter. They replace the `[Profit]` ones (and account configs') for inbounds. A missing line uses the `[Profit]` one. Accepting ignores the maximums. |
| `RAP Only Min Algorithm Profit` | Trades with no valued item on either side must also win at least this much RAP Algorithm, on top of the profits above (accepting and countering). RAP can be pushed up; the sales the algorithm reads can't. `1` = any algorithm win, between -1 and 1 = a share of your side, `None` or missing = off. |
| `Max Duplicates Owned` | Extra copies of an item you're allowed to own, for trades people send you (accepting and countering). Replaces the [Items] one for inbounds. 2 = you can own up to 3. Default 2. |
| `Max Duplicates From Trader` | Extra copies of the same item you'll take from the person who sent the trade. 2 = up to 3 of one item. Default 2. |
| `Min Items Yours` / `Max Items Yours` / `Min Items Theirs` / `Max Items Theirs` | How many items each side of a counter can have, replacing the [`[Trade Rules]`](trading-settings.md) ones. Accepting isn't affected. Delete a line to use the `[Trade Rules]` one. |
| `Counter` | Counters trades that aren't accepted. The counter keeps as much of their trade as it can, changing as few items as possible to pass your inbound gains. |
| `Skip Countering Wins` | Leaves trades that are already a win in Overall Value alone instead of countering. |
| `Decline If No Counter` | When no counter passes your config, declines the trade (needs `Counter`). False leaves it in your inbounds to be tried again next check. Missing counts as True. |
| `Lower Profit If No Counter` | When no counter meets your inbound profit, lowers the profit a bit at a time until one does, instead of declining. It only lowers the settings that blocked every counter: first the one that blocked the most on its own (the Sole Failure in the decline webhook), then all of them together. Whatever it sends is still a win in both Overall Value and RAP (at least 0.1% of what you give), and the webhook says what was lowered. Once sent, it's only cancelled if it stops being a win. Missing counts as False. |
| `Lowest Profit Percent` | How low `Lower Profit If No Counter` can go, in % of your inbound profit settings. 50 = never below half, 0 = down to the smallest win. Default 50. |
| `Max Counters Per Trader` | The same counter is never sent to a trader twice. After this many counters to one trader (within `Counter Memory Hours`), their trades are declined instead of countered. A trade that passes `Accept Good Trades` is still accepted. 0 = no limit. Default 3. |
| `Bot Reply Minutes` | A counter-back made within this many minutes of your counter counts as instant. Default 20. |
| `Bot Replies` | After this many instant counter-backs in a row, the trader is treated as a bot and declined instead of countered. 0 = off. Default 3. |
| `Counter Memory Hours` | How long the counters you sent and their replies are remembered (saved in `counter_history.json`). Default 24. |
| `Check Every Minutes` | Minutes between checks. Missing, 0 or negative falls back to 30. |

## What gets accepted
A trade is accepted only if it:
- passes your **minimum** inbound gains (above; any not set come from [`[Profit]`](trading-settings.md)). Maximums and score % are ignored, because a bigger win is still a win.
- passes your [`[Items]`](filtering-items.md) rules for the items you'd receive.
- doesn't ask for your Robux.
- doesn't give you projected items.

Before accepting, it re-checks the prices of anything it hasn't looked at in the last 6 hours.

It checks all your inbounds first, then accepts the ones that pass biggest overall win first. Accepting a trade usually breaks your other inbounds that asked for the same items, so the best one goes through and the rest are skipped. Items you just received count toward `Max Duplicates Owned` for the next trade.

> [!CAUTION]
> Accepting can't be undone. Only turn on `Accept Good Trades` once your minimum gains are where you want them. Loose minimums (like `Minimum Value Gain = 1`) will accept near-even trades.
