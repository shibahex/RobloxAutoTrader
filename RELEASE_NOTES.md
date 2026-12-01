## What's new

### Run the bot from a web page
- The download now comes with `tradebot-site` (`tradebot-site.exe` on Windows). Run it from the bot's folder and it opens a page in your browser.
- **Bot:** start, stop and restart it, and watch its log as it happens.
- **Setup:** every setting explained in plain words, with example trades the bot makes from your settings. Save a setup under a name and switch between them.
- **Accounts:** add, turn off or remove accounts, with each one's Rolimons value, RAP and this week's trades. Log in through a Firefox window, or paste a cookie.
- **Trades:** sent, incoming, completed and ended trades, with the full breakdown of each. "Counter back" finds counters for you to pick from, and sends nothing until you confirm.
- **Stats, Players, Trade ads, Mass send:** accept rates by where traders were found, who the bot looked at, the ads it posted, and the Mass Sender step by step.
- It only runs on your own computer and can't be reached from others. Saving backs up `config.cfg` to `config.backup.cfg` first, and a running bot picks up the changes on its next round.
- The menu in `TradebotRBX` is still there. Use whichever you like.

### Trade partners
- The bot remembers every trade it sends and how it ended, and learns who accepts: by where they were found, whether they were online, their Rolimons profile, and how the trade looked to them.
- `Compare Traders` makes a trade for several traders and sends only the best one, so your daily trades go to people likely to accept.
- Separate cooldowns after a trade is accepted, declined or expired, and `Max Declines` to stop asking someone.
- Reads traders' Rolimons trade ads, wishlists and NFT lists, and makes trades that fit them when one passes your config.
- New `Pick Trade By` options: `highest_likely_profit` and `highest_accept_chance`.

### Mass Sender
- Sends a trade to every owner of the items you want (`Send To = Owners`), to everyone in the normal queue (`Queue`), or to owners of valued items in a price range (`Value Range`).
- Has its own profit settings, or a whole config file (`Config File`, example in `configs/mass/legit.cfg`).
- Accounts share the work and carry on where they left off after a restart.

### Trade limit
- Accounts follow Roblox's limit of 100 trades per 24 hours, starting at the first trade. An account that hits it waits until its window ends.
- `Max Trades Per Hour` spreads trades out, and `Reserved Trades` keeps some for the Mass Sender.
- Accounts that can't trade, like ones without Premium, are paused and skipped.

### Inbounds
- `Lower Profit If No Counter` looks for a counter with a bit less profit instead of declining. What it sends is still a win in Overall Value and RAP.
- `Max Robux To Pay` accepts winning trades that ask you to add Robux, up to this much. Off in older configs.
- `Never Decline` leaves trades that don't pass open.
- Counters can have their own item counts (`Min Items Yours` and the rest in `[Inbounds]`).

### Finding traders
- `Scrape Rolimon Ads` now works: trade only with people who just posted a Rolimons trade ad.
- `Max Trader Value` skips traders with large inventories.

### Projected items
- `Valued RAP Spike` catches valued items whose RAP was pushed up by one huge sale.
- `Min Price Difference` flags RAP items whose lowest price is far from their RAP.

### Other changes
- When a trader's quality filter refuses a trade, the bot sends them the passing trade with the closest RAP ratio instead.
- `Robux Divider` sets how much Robux is added. It replaces `Robux Divide Percentage`, which did nothing.
- The default config and the presets have new numbers. New setups post trade ads and can pay up to 100 Robux on a winning inbound, so check `[Trade Ads]` and `Max Robux To Pay` if you don't want that.

### Updating
Move your `config.cfg` and the bot's `.json` / `.jsonc` files into the new folder. Older configs still work, and new settings they don't have use their defaults.
