# AI usage

On macOS, open **Bar** in Nimble's toolbar. Turn on **Show Workspace bar**, then add the providers you want Nimble to check. Once you add one, the **AI usage** widget shows on every display unless you turn it off in that display's widgets. None is added by default, and you don't need a script or a token to paste.

| Provider | Sign in with | Where the limits come from |
| --- | --- | --- |
| Claude | Claude Code | Nimble uses Claude Code's saved login to check `https://api.anthropic.com/api/oauth/usage`. On macOS, Keychain may ask you to allow access. |
| Codex | Codex CLI | Nimble asks the local app-server for `account/rateLimits/read`. The CLI uses ChatGPT's `https://chatgpt.com/backend-api/wham/usage` and, if needed, refreshes its login at `https://auth.openai.com/oauth/token`. |
| GitHub Copilot | GitHub CLI (`gh auth login --hostname github.com`) | Nimble uses the saved GitHub login to check `https://api.github.com/copilot_internal/user`. Sign in with the GitHub account that has Copilot. |
| Antigravity | Antigravity CLI (`agy`) | Nimble runs the CLI's `/usage` command. The CLI handles Google's quota service (`cloudcode-pa.googleapis.com`, including `v1internal:retrieveUserQuota`) and its own login at `https://oauth2.googleapis.com/token`. |

Nimble sends the Claude and GitHub credentials only to their respective endpoints and never saves or logs them. The other checks use the tools you installed and the logins they already hold. **Remove** stops checks for that provider and clears its reading from the bar.

## When Nimble checks

- **Check interval** defaults to 5 minutes. Choose 1, 2, 5, 10, 15 or 30 minutes. Scheduled checks run only while a visible bar shows the **AI usage** widget. Opening the panel shows the last readings and checks only providers that are due.
- **Claude** is checked at most every 10 minutes, and **Refresh** checks it again only 2 minutes after its last check, because Claude's usage service turns away clients that ask often and keeps doing so for minutes.
- **After a provider turns a check away** (HTTP 429), Nimble waits 10 minutes before trying it again, then 20, then 30, until a check succeeds. The panel says when the next check is.
- **The last good readings are saved** in Nimble's data folder as `ai-usage.json`: each provider's limits, reset times, plan and when it was checked, never a credential. After a restart Nimble shows them and checks a provider only once its reading is due.
- Opening the panel checks each provider unless it was checked in the last 60 seconds.
- **Refresh** checks all added providers without waiting for the interval.

The **Bar** page saves these choices in `settings.toml`:

```toml
[aiUsage]
providers = ["claude", "codex", "copilot", "antigravity"]
intervalMinutes = 5
display = "byProvider" # or "lowest"
```

Without a saved `display`, the widget shows each provider. A saved `lowest` stays.

## What you see

- **Lowest balance** shows a ring and the lowest provider balance. A provider's balance is what its 5-hour session window has left, or 0% once any of its limits, such as the weekly one, has run out; a provider without a session window shows its lowest limit. The ring is amber below 30% and red below 10%; the percentage keeps the bar's text colour. With no reading it says **AI —**.
- **By provider** shows each provider's mark and balance in the bar's text colour. Rest the pointer on the widget, or select it, to see each provider, in the order Claude, Codex, Copilot and Antigravity, with one row for each limit: a bar in the provider's colour for how much is left, a tick for the balance you would have if you used it evenly until the reset, and when it resets. A figure below 30% is amber. Limits for a model group, such as Antigravity's, sit under the group's name. The header says when the providers were last checked and has **Refresh**.
- **N resets available** appears beside a provider's name in the panel only when its check reports how many limit resets you can use now. Codex reports the free resets on your account.
- **A pace line** marks how much would be left if you used a limit evenly. A reading to the left of the line is behind pace. The line needs both a reset time and a window length.
- **Stale** means Nimble kept an older reading because a check failed or the reading is more than 15 minutes old (longer if the check interval is longer). The panel explains what went wrong, including which tool to sign in with or whether the provider is rate limiting checks. The bar dims a stale balance; the panel says how old it is.
