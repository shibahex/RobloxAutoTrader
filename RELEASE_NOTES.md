## What's new

### Fix: no more trades to inactive bundle resellers
- Roblox doesn't list who owns a bundle, so the bot finds traders for a bundle through the people reselling it. A resale listing has no date and stays up until it sells, so the bot was sending trades to players who listed it years ago and quit.
- A bundle reseller now only gets a trade if they got one of their other limiteds in the last `Recent Owner Days`, or have an item on hold (just bought or traded for). The bundle itself doesn't count.
- Normal items are unchanged: their owners still need to have got the item in the last `Recent Owner Days`.
