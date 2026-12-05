[← Config guide](README.md)

# [Finding Traders]

How the bot finds people to trade with: it picks a random item that passes these filters and checks who recently got one.

| Setting | What it does |
|---|---|
| `Min Item Value` | Item's Value must be at least this. |
| `Min Item RAP` | Item's RAP must be at least this. |
| `Min Item Owners` | Item must have at least this many owners. |
| `Min Item Demand` | Item's Rolimons demand must be at least this. |
| `Min Item Trend` | Item's Rolimons trend must be at least this. |
| `Scan Type` | `rap` = only items without a Rolimons value, `value` = only valued items, `both` = either. |
| `Scan Rares` | Only used with `Scan Type = both`: `True` = only rare items, `False` = only non-rare items. |
| `Owner Pages Per Scan` | Owners are read a page (100 owners) at a time: each time an item is picked, the bot reads its next this-many pages, carrying on where the last scan of that item stopped, and tries every owner on them who got it recently. Once every page has been read, the item is skipped. Bundles: Roblox doesn't list their owners, so the bot reads the people reselling them instead. Default `2`. |
| `Recent Owner Days` | Only owners who got the item in the last this many days count (they're likely still trading). Bundles have no owner list, so their resellers are used, and a resale listing can be years old: a reseller only counts if they got one of their **other** limiteds in the last this many days (an item on hold counts too). Default `7`. |
| `Remember Scanned Owners Days` | How long the bot remembers where it stopped on each item (saved in `owner_scan_cache.json`, shared by all accounts). An item whose owners were all read is skipped until then. After this many days it starts from its first page again. `0` = don't remember. Default `3`. |
| `Scrape Rolimon Ads` | `True` = only trade with people who just posted a Rolimons trade ad (they're trading right now), **instead of** owners of the items above, so the item settings on this page are ignored. New ads are checked every minute; people already tried this run, or traded with recently, are skipped. Default `False`. |

All the minimums are whole numbers. An item without a value, demand or trend passes that check. If nothing matches these filters, the bot says so and waits.
| `Min Trader Items` | Skips people with fewer tradeable items than this, after your [`[Items]`](filtering-items.md) rules. Whole number. |
| `Max Trader Value` | Skips people whose tradeable items add up to more than this (Rolimons value, RAP for unvalued items). Rich traders rarely accept RAP trades, so this aims at smaller ones. Inbounds and the Mass Sender aren't affected. `None` = no limit. |
