### Fixes
- Bundle scans no longer trade inactive players. Resellers now need a limited they got in the last `Recent Owner Days` (or an item on hold).
- Running from source on Python 3.11 or older crashed on startup (Discord webhook code).

### New
- Accept or decline incoming trades from the web page, or decline all the losing ones at once.
- "Hide invalid trades" hides incoming trades that ask for items you don't have anymore.
- `Allow Slow Sellers` (`[Items]`): take RAP items that sell slowly if the trade wins RAP Algorithm. Off by default.
- `Limit Retry Minutes` (`[Trade Partners]`): how soon to check again after Roblox refuses for the daily limit. Also on the Trade limits page.
- `RAP Spike` (`[Projected]`, was `Valued RAP Spike`): now also catches RAP items whose RAP was pushed far above what they sell for. The old name still works.
- `RAP Only Min Algorithm Profit` (`[Inbounds]`): trades with only RAP items must also win this much RAP Algorithm before they're accepted or countered. Off by default.
