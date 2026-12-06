[← Config guide](README.md)

# [Projected]

A projected item is one whose price is being pushed up on purpose, so its RAP is higher than what it really sells for.

## How the bot decides an item is projected
When the bot looks up an item's sales data (see [How the bot gets sales data](README.md#how-the-bot-gets-sales-data)), it compares today's price with the item's **typical price**: the middle daily price of the last 90 days. If they're too far apart, the item is projected. `Max Price Rise` and `Max Price Drop` set how far is too far.

Example, today's price 10,000 with the default `0.35` / `-0.35`:

| The typical price is | Means | Result |
|---|---|---|
| under 6,500 | the price shot up | projected (Max Price Rise) |
| over 13,500 | the price crashed | projected (Max Price Drop), but only if RAP is also over 13,500 |
| between | normal movement | fine |

A one-day spike or dip doesn't move the typical price, so an item whose price went back to normal isn't projected. An item whose price slowly came down isn't projected either once its RAP has come down with it.

## What happens to projected items
- Items you'd **receive** that are projected are left out, so trades for them aren't made.
- New trades never ask for projected items.
- Trades you already sent are cancelled when an item you'd receive becomes projected, or one you send does. Each can be turned on or off in [`[Outbounds]`](outbound-settings.md).
- Inbound trades that give you a projected item are never accepted.
- Your **own** projected items can still be traded away in new trades. With `Prioritize Sending Projecteds = True` (default), when several trades pass, the one giving away the most of them is picked.
- **Valued items** are never treated as projected unless `Check Valued Items = True`. Rolimons sets their value, so a jump in their sales price doesn't change what they're worth.

## Settings
| Setting | What it does |
|---|---|
| `Use Rolimons Projected Flag` | `True` also treats items Rolimons marks as projected as projected, on top of the bot's own check. |
| `Check Valued Items` | `True` checks valued items like RAP items. `False` (default) never treats a valued item as projected. |
| `Max Price Rise` | How far **below** today's price the typical price can be. `0.35` = 35%. Default `0.35`. |
| `Max Price Drop` | How far **above** today's price the typical price can be, as a negative number. `-0.35` = 35%. Default `-0.35`. |
| `Prioritize Sending Projecteds` | `True` (default) picks the passing trade that gives away the most of your projected items, so you get rid of them before their price drops. `False` leaves them to `Pick Trade By` like any other item. |
| `Min Price Difference` | **RAP items only** (no Rolimons value). Projected when the item's lowest price on the market is at least this far from its RAP, **above or below**. `0.3` = 30% of RAP, a whole number = Robux. `None` (default) = off. Items nobody is selling aren't checked. Example: RAP 1,000 with `0.3` → projected if the lowest price is under 700 or over 1,300. |
| `RAP Spike` | Projected when the item's current RAP is at least this far **above** its typical price (the middle daily price of the last 90 days, saved by the bot's scan). Works for valued and RAP items, even with `Check Valued Items` off. Catches RAP pumped by a few overpriced sales. `0.45` = 45% of RAP, a whole number = Robux. `None` = off. Most RAP items sit within 25% of their typical price. Example: typical price 5,000 with `0.45` → projected once RAP is over about 9,100. The old name `Valued RAP Spike` still works. |

For `Max Price Rise` and `Max Price Drop`: a number between -1 and 1 is a share of today's price, a whole number is Robux (e.g. `1000` = 1,000 Robux below today), and `None` turns that direction off. Setting `Max Price Drop = None` still catches spikes but stops flagging items that crashed.
