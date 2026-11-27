# Config Guide

The bot reads its settings from `config.cfg`. Each section of the config has its own page, listed below.

> [!IMPORTANT]
> **`[Profit]` and `[Trade Rules]` decide which trades get sent.** Profit, robux, and how many items go on each side all live there. If you want different trades, that's what you change.
>
> Every other section is tweaking: who the bot looks for, how fast it searches, what it does with inbound and outbound trades, and logging. `[Items]` is the one exception worth knowing about: it can rule items out (like duplicates or slow sellers), so it affects which items show up in trades, but not whether a trade is good enough.

## Sections

**Start here:** [`[Profit]` and `[Trade Rules]`](trading-settings.md) decide which trades get sent.

Everything else is tweaking:

| Section | What it's for |
|---|---|
| [[Picking Trades]](filtering-generated-trades.md) | How long the bot searches, and which trade it picks. |
| [[Items]](filtering-items.md) | Items the bot won't trade for or give away. |
| [[Finding Traders]](getting-owners-of-items.md) | How the bot finds people to trade with, and who it skips. |
| [[Trade Partners]](trade-partners.md) | Who gets your ~100 daily trades: cooldowns, who's online, picking the best trader, pacing. |
| [[Projected]](projected-detection.md) | Avoiding items with faked prices. |
| [[Inbounds]](inbound-settings.md) | Accepting and countering trades sent to you. |
| [[Mass Sender]](mass-sender.md) | Sending a trade to every owner of items you want, before normal trading. |
| [[Outbounds]](outbound-settings.md) | When to cancel trades you've sent. |
| [[Trade Ads]](trade-ads.md) | Posting Rolimons trade ads. |
| [[Discord]](discord.md) | Webhook notifications. |
| [[Debug]](debug.md) | Test mode and extra logging. |
| [[Info]](info.md) | The preset description. |

Something not working? See [Troubleshooting](troubleshooting.md).

---

## Getting a config
`configs/` has ready-made presets. Use **Config Manager > Use a preset for config.cfg** to copy one over your `config.cfg`.

| Preset | For |
|---|---|
| `rap_config.cfg` | RAP items only |
| `rap_algorithm.cfg` | RAP items, judged by the RAP Algorithm. Don't use with valued items |
| `small_value.cfg` | Inventories worth about 10–30k, with valued and RAP items |
| `big_value.cfg` | Inventories with lots of valued items (50k+ Value) |
| `rap_to_value.cfg` | Trading RAP items into valued items |
| `value_to_rap.cfg` | Trading valued items for RAP wins |

To change `config.cfg` without opening the file, use **Config Manager > Edit config.cfg**: pick a section and a setting, and it shows the setting's notes and the easiest way to change it (a numbered list for settings with a few options, True/False, add/remove for item lists like `Never Give` by ID or name, on/off for tags, and a builder for `Pick Trade By`). Comments are kept, the old file is saved as `config.backup.cfg`, and a change that would stop the config from loading isn't saved.

To give one account its own settings, use **Config Manager > Account configs**, pick the account, then a section (`[Profit]`, `[Trade Rules]`, `[Items]`, `[Picking Trades]`, `[Outbounds]` offsets). An account config only holds the settings you change there; everything else comes from `config.cfg`.

## Writing values
- `True` / `False` for on/off settings.
- `None` turns a setting off, but **only where this guide says so**.
- Some settings must be a **whole number**. `None` or a decimal there stops the bot from starting.
- Lines starting with `#` are notes and are ignored.

## The 4 numbers
Every trade is judged with these:

| Number | What it is |
|---|---|
| **RAP** | Roblox's recent average price. |
| **Value** | The Rolimons value. Items Rolimons hasn't valued count as **0**. |
| **Overall Value** | The Rolimons value if the item has one, otherwise its RAP. |
| **RAP Algorithm** | The bot's estimate of what an item really sells for, from its sales history. It ignores price spikes, so it's harder to fool than RAP. |

**Gain** = what you receive minus what you give, measured in one of these numbers.

## Value vs Overall Value
- **Value** only counts items Rolimons has valued. RAP items count as **0**.
- **Overall Value** counts every item: its value, or its RAP if it has none.

So one trade can lose Value and still be a win. A real trade the bot made:

| | You give | You get | Gain |
|---|---:|---:|---:|
| Valued items | 4000 | 3500 | |
| RAP items | 2903 | 4015 | |
| **Value** (valued items only) | 4000 | 3500 | **−500** |
| **Overall Value** (everything) | 6903 | 7515 | **+612** |

The items: you gave Traffic Cone (valued), Entombed Miner's Headlamp and Specter Time Fedora, and got Bighead (valued), Guardian Angel Wings and Sinister Branches.

That's why the Discord webhook can say **"Value Profit: -500"** on a trade titled **"612 profit"**. Both are right; they measure different things. To allow trades like this, `Min Value Profit` must be −500 or lower, or `None`.

## How the bot gets sales data
RAP Algorithm, daily sales, sales gaps and projected checks all come from Roblox's sales history for each item (the price and volume charts on the item's page). The bot looks it up when it loads someone's inventory, and saves it in `projected_checker.json`. An item is looked up again when its saved data is more than 2 days old, or its lowest price has moved 50% or more since. Outbound trades re-check items whose data is more than 6 hours old.

From the last 90 days of that history (`[Items]` `Sales History Days`; the whole history if those days have too few sales):

| Number | How it's worked out |
|---|---|
| **RAP Algorithm** | The average of the low points (dips) in the item's sale prices. The history is split into thirds, and a third that's far off from the others is ignored first. Because it uses the dips, a few inflated sales don't raise it. |
| **Daily sales** | An estimate of sales per day: the peaks of the sales-volume chart added up and divided by 120 days (80 if a third was ignored). |
| **Sales gap** | The average number of days between days that had sales. |

## Settings that do nothing
`[Trade Rules]` `Robux Divide Percentage` in older configs isn't read anymore and can be deleted. [`Robux Divider`](trading-settings.md#robux) replaced it; it works differently, so the old value isn't carried over (the default is `4`, the same as before).
