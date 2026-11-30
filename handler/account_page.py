"""
--account-settings JSON: one account's own settings (account_configs.jsonc)
for the web page, read and changed with the same rules as the Config
Manager.
  {"user": id, "set": {key: "text" or null (back to config.cfg)}?}
Prints "ACCOUNT_SETTINGS {"settings": [{"key", "section", "option",
"everyone", "own", "choices", "items"}], "mass": bool}" or {"error"}.
"""

import json

from handler.account_settings import (
    ACCOUNT_OPTIONS,
    LIST_OPTIONS,
    MASS_SENDER_KEY,
    HandleConfigs,
    choices,
    shown_name,
    shown_value,
)


def settings(user) -> dict:
    configs = HandleConfigs()
    own = configs.get_config(user)
    rows = []
    for key in ACCOUNT_OPTIONS:
        section, option = shown_name(key)
        rows.append({
            "key": key,
            "section": section,
            "option": option,
            "everyone": shown_value(key, configs.main_values.get(key)),
            "own": shown_value(key, own[key]) if key in own else None,
            "choices": choices(key),
            "items": key in LIST_OPTIONS,
        })
    return {"settings": rows, "mass": MASS_SENDER_KEY in own}


def change(user, changes: dict):
    """Sets (or with None, removes) each setting. All are checked first."""
    configs = HandleConfigs()
    parsed = {}
    for key, text in changes.items():
        if key not in ACCOUNT_OPTIONS:
            raise ValueError(f"{key} can't be set per account")
        if text is None:
            parsed[key] = None
            continue
        try:
            parsed[key] = configs.parse(key, text)
        except ValueError as e:
            section, option = shown_name(key)
            raise ValueError(f"{option}: {e}") from e
    for key, text in changes.items():
        if text is None:
            configs.reset_value(user, key)
        else:
            configs.set_value(user, key, parsed[key])


def run(argv: list[str]) -> int:
    try:
        request = json.loads(argv[0])
        user = int(request["user"])
        if request.get("set"):
            change(user, request["set"])
        result = settings(user)
    except (IndexError, KeyError, TypeError) as e:
        result = {"error": f"Bad request: {e}"}
    except ValueError as e:
        result = {"error": str(e)}
    print("ACCOUNT_SETTINGS " + json.dumps(result), flush=True)
    return 0
