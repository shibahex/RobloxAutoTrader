# tradebot-site

A web page for running TradebotRBX without touching files or the terminal:
start and stop the bot, see its trades and what it's doing, set it up, and
mass send.

One Rust program, `tradebot-site`, runs a small server on your computer and
opens the page. The page is Rust too (Leptos, compiled to WebAssembly) and is
built into the program, so there's one file to ship.

```
site/
├── shared/   types both sides use: a mismatch is a compile error
├── server/   axum: config.cfg, configs/, cookies.json, trade_partners.json
└── web/      the page
    └── src/guide.rs   the setup: friendly names -> real settings
```

## Run it

Releases come with it: run `tradebot-site` from the bot's folder. From source:

```sh
nix develop
./build.sh
./target/release/tradebot-site   # opens http://127.0.0.1:7878
```

Without `nix develop`:
`nix shell nixpkgs#{rustc,cargo,lld,trunk,wasm-bindgen-cli,binaryen} -c ./build.sh`

Before committing: `cargo fmt --all` (settings in `rustfmt.toml`) and
`cargo clippy`. rustfmt leaves the `view! { ... }` markup alone, so keep those
lines readable by hand.

It finds the bot's folder itself (here, next to the program, or one folder
up). Or: `tradebot-site --bot-dir PATH --port 7878 --no-open`.

**Start / Stop** runs the bot as this program's child: `.venv/bin/python
main.py --trade` from the source, or `TradebotRBX --trade` from a release
(`--trade` = start trading with no menu and no "press Enter" prompts). Use
`--bot-cmd "..."` to run something else. Stop sends Ctrl+C and waits up to 10
seconds. Closing tradebot-site stops a bot it started. A bot started in
another window is noticed (its log keeps changing) but can't be controlled
from here.

## The page

**Bot.** Start, stop, restart, and the bot's log as it happens, with filters
(trades, incoming, finding people, trade ads, problems) and search. The top
bar always shows whether it's running.

**Trades.** Each account's sent, incoming, completed and ended trades, from
Roblox. Open one for its breakdown: both sides with pictures, and Overall,
Value, RAP and Algorithm given, got and won (Robux counts in all but Value),
the way the bot's webhook counts them. A breakdown loads when you open it,
and inventories are kept 5 minutes, because the bot shares Roblox's rate
limit.

**Players.** People the bot looked at lately (from its log) and what
happened. Open one for their Rolimons value, RAP and item history.

**Trade ads.** The Rolimons ads the bot posted, with item pictures.

**Stats.** Sent trades per day by result (chart or table), incoming results,
and the accept rate by where the bot found people.

**Mass send.** `[Mass Sender]` step by step: search the item you want, click
the items you'll give from your inventory, set the profit, and see a table of
which item-for-item trades would pass before turning it on.

**Accounts.** A card per account: Roblox avatar, Rolimons value and RAP,
whether it's trading or paused (and why), and this week's trades from
`trade_partners.json` (sent, accepted, countered, declined). Turn accounts on
and off, remove them, or add one: paste its 2FA key and log in through the
Firefox window that opens (`main.py --browser-login`, Selenium), or paste the
cookie instead. Roblox checks the cookie before it's saved. Cookies never
reach the page.

**Setup.** The config in 7 steps: Style, Profit, Items, Traders, Incoming,
Ads & alerts, Safety. Settings are regrouped and renamed by what they do, and
shown the way people think about them:

| In the page | In config.cfg |
|---|---|
| "At most 8 %" (Percent picked; type 8, not 0.08) | `Max Overall Profit = 0.08` |
| "You give 2 to 4 items" | `Min Items Yours` / `Max Items Yours` |
| "Own at most 3 copies" | `Max Duplicates Owned = 2` |
| "Lowest demand: Normal" | `Min Demand = 2` |
| "Smart" | `Pick Trade By = highest_likely_profit` |

Settings that only matter when something else is on stay hidden until it is.
Less common ones sit under "More options". A field whose settings aren't in
the config doesn't show. Discord webhooks get a "Send test" button.

**Config.** Every setting by its real name, grouped by what it's about, with
the same pictures and example trades as Setup where one fits.

Nothing is written until you press Save. The server checks every value and
saves all or none, and backs up `config.cfg` to `config.backup.cfg` first.
A running bot reads `config.cfg` (and `account_configs.jsonc`) again at its
next round when either changes, so there's no need to restart it.

**Saved configs.** Setup's first step saves `config.cfg` under a name
(`configs/mine/NAME.cfg`) and switches between saved ones.

**Example trades.** The live example on Setup and Config steps is made by the
bot itself (the config tester), with a made-up trader holding Rolimons items
or with people the bot looked at. Each profit setting also shows a made-up
trade with every gain checked, giving any items or one account's own.

**Counter back.** Trades, Counter back (or "Counter this trade" on an
incoming one): type the profit you want, pin items it must have, and the bot
finds trades to pick from. Nothing is sent until you pick one and confirm.

The tester and counter tools run the bot briefly. Their logs go to
`logs/tools`, so they never push the bot's own logs out.

## What it talks to

Besides your files: Roblox (pictures and names, checking a new cookie, and
with each account's cookie its trades and inventory), Rolimons (item names,
account value, and a player's history when you open them, at most 10 a
minute), and Discord (only when you press "Send test"). Nothing else.

Rolimons only lets www.rolimons.com read its data, so the page can't fetch it
from your browser directly; the local server does it for the page.

## Safety

- Listens on `127.0.0.1` only, and only answers requests addressed to
  `127.0.0.1:<port>` or `localhost:<port>` (stops DNS rebinding).
- Changes need an `x-tradebot` header. Other sites can't send it without a
  CORS preflight, which the server never allows, so a page you visit can't
  change your config through your browser.
- Files are written through a temporary file and a rename, like the bot does.

## Not done yet

- The server checks types (numbers, on/off, choices), but some rules only
  the bot knows ("must be a whole number"). A `--check-config` flag in the
  bot would let the server ask it.

Montserrat (`web/fonts/`) is under the SIL Open Font License, see
`web/fonts/OFL.txt`.
