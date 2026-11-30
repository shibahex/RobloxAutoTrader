[← Config guide](README.md)

# [Mass Sender]

Sends trades that each give one of your `Always Send` items (when set), made with their own profit settings. `Send To` picks who gets them:

- **Owners** (default): **every owner** of the items in `Always Receive`, before normal trading. Each account does this at the start of its round, then goes on to trade normally.
- **Queue**: the normal trader queue. Each trader is offered a mass trade first, then a normal one if no mass trade passes (unless `Only Mass Send`). Needs `Always Send`. Use it to get rid of one item for big wins, like a projected item.
- **Value Range**: like Owners, for every valued item worth `Min Target Value` to `Max Target Value`, most valuable first.

## How it works (Owners and Value Range)
For each target item, the bot reads its owners a page at a time, all owners, not only recent ones. Every owner who can trade gets one trade that:
- asks for that item (plus any of their other items that fit), and
- gives at least one of your `Always Send` items, when that's set.

The trade has to pass the profit settings in this section (and your other rules, like `[Trade Rules]` and `[Items]`). An owner is skipped when no trade passes, when their copy is filtered out by your `[Items]` rules, or when you traded with them recently.

The bot remembers where it got to on each item (saved in `mass_sender_owners.json`, shared by all accounts), so it carries on across rounds and restarts, and the accounts split the owners between them. Once every owner of an item has had a trade, that item waits `Resend After Days` before starting over.

When an account hits its trade limit, it pauses and the other accounts carry on where it left off.

## Settings
| Setting | What it does |
|---|---|
| `Enabled` | `True` turns the Mass Sender on. Default `False`. |
| `Send To` | `Owners`, `Queue` or `Value Range` (see above). Default `Owners`. |
| `Min Target Value` / `Max Target Value` | `Send To = Value Range`: the Rolimons values of the items to target, in Robux. `None` = no limit that way; at least one is needed. |
| `Always Receive` | Item IDs to target, separated by commas. Needed with `Send To = Owners`. |
| `Always Send` | Your item IDs. Every mass trade gives at least one of them. `None` = any of your items. If the account owns none of them, it skips the Mass Sender. |
| `Keep For Mass Trades` | `True` = only mass trades give the `Always Send` items: normal trades and counters never offer them, and inbounds that ask for them aren't accepted. Default `False`. |
| `Resend After Days` | How long an item waits, once all its owners had a trade, before they all get one again. Default `7`. |
| `Only Mass Send` | `True` = no normal trading. Once the Mass Sender is done, the account pauses for an hour, then checks it again (new owners, or `Resend After Days` passed). With `Send To = Queue`: traders only get mass trades, and an account with none of the `Always Send` items pauses. Default `False`. |
| `Config File` | Another config file used for mass trades only, read over this one: any line in it (`[Profit]`, `[Trade Rules]`, `[Picking Trades]` `Pick Trade By`, ...) wins for mass trades. It only needs the lines that differ. With a `Config File`, this section's profit lines aren't used: mass trades use the file's `[Profit]`, and this config's `[Profit]` for anything the file doesn't set. `None` = no file. Files go in `configs/mass/` (the web page makes and edits them there). Example: `configs/mass/legit.cfg`. |
| `Min/Max ... Profit` | RAP, Value, Overall and Algorithm profit for mass trades, same meaning as in [`[Profit]`](trading-settings.md). They replace the `[Profit]` ones for mass trades. A missing line uses the `[Profit]` one. |

> [!WARNING]
> `None` on a profit line here means **no limit**, not "use `[Profit]`'s". To use the `[Profit]` value, delete the line.

## Sent mass trades
The outbound checker cancels mass trades by the [`[Outbounds]`](outbound-settings.md) rules, judged by this section's profit settings (not `[Profit]`'s). The bot remembers which trades were mass sent for 14 days (in `mass_sent_trades.json`).
