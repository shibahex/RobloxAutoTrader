[← Config guide](README.md)

# [Mass Sender]

Sends a trade to **every owner** of the items you want, before normal trading. Each account does this at the start of its round, then goes on to trade normally.

## How it works
For each item in `Always Receive`, the bot reads its owners a page at a time, all owners, not only recent ones. Every owner who can trade gets one trade that:
- asks for that item (plus any of their other items that fit), and
- gives at least one of your `Always Send` items, when that's set.

The trade has to pass the profit settings in this section (and your other rules, like `[Trade Rules]` and `[Items]`). An owner is skipped when no trade passes, when their copy is filtered out by your `[Items]` rules, or when you traded with them recently.

The bot remembers where it got to on each item (saved in `mass_sender_owners.json`, shared by all accounts), so it carries on across rounds and restarts, and the accounts split the owners between them. Once every owner of an item has had a trade, that item waits `Resend After Days` before starting over.

When an account hits its trade limit, it pauses and the other accounts carry on where it left off.

## Settings
| Setting | What it does |
|---|---|
| `Enabled` | `True` turns the Mass Sender on. Default `False`. |
| `Always Receive` | Item IDs to target, separated by commas. Needed when `Enabled = True`. |
| `Always Send` | Your item IDs. Every mass trade gives at least one of them. `None` = any of your items. If the account owns none of them, it skips the Mass Sender. |
| `Resend After Days` | How long an item waits, once all its owners had a trade, before they all get one again. Default `7`. |
| `Only Mass Send` | `True` = no normal trading. Once the Mass Sender is done, the account pauses for an hour, then checks it again (new owners, or `Resend After Days` passed). Default `False`. |
| `Min/Max ... Profit` | RAP, Value, Overall and Algorithm profit for mass trades, same meaning as in [`[Profit]`](trading-settings.md). They replace the `[Profit]` ones for mass trades. A missing line uses the `[Profit]` one. |

> [!WARNING]
> `None` on a profit line here means **no limit**, not "use `[Profit]`'s". To use the `[Profit]` value, delete the line.

## Sent mass trades
The outbound checker cancels mass trades by the [`[Outbounds]`](outbound-settings.md) rules, judged by this section's profit settings (not `[Profit]`'s). The bot remembers which trades were mass sent for 14 days (in `mass_sent_trades.json`).
