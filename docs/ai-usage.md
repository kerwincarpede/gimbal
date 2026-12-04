# AI usage

The Workspace bar can show how much of your AI quotas is left. Nimble reads a small file that your own script writes. It never asks a provider for your usage, and it makes no network request of its own for this.

On macOS, open the **Bar** page in Nimble's toolbar, then turn on **AI usage** under a display's widgets. It is off until you do.

## What you see

- **The bar** shows a ring and a percentage: the lowest balance across your providers. The ring is amber below 30% or when any limit is behind pace, and red below 10%. With no reading, it says **AI —**.
- **By provider**: choose **Bar → AI usage display → By provider** to show each provider's mark and its own lowest balance instead, in provider-id order. A provider without a mark of its own shows its initial, one without a reading shows **—**, and a stale reading is dimmed with its age. The tooltip names each provider and its limiting window. **Lowest balance** is the default. The choice is saved as `aiUsage.display` in `settings.toml`.
- **The panel** opens from the ring. It shows the lowest balance, then each provider with its limits, the balance left and when each resets. Opening it shows only what Nimble last read; it never looks anything up.
- **A pace line** is a white mark on each limit's bar. It sits at the balance you would have left if you used the limit evenly until it resets. A bar left of its line turns amber, whatever the balance, and its provider shows a warning such as "Weekly is 18% behind pace. At this rate it runs out on Saturday." The warning names the weekday, or the time when that is today.
- **A stale reading** dims and shows its age. A provider with no limits says **No reading**, followed by its `error` if it wrote one.

## The file

Nimble reads `~/.config/nimble/widgets/ai-usage.json` and watches its folder, so a change shows within a second. The folder does not need to exist when Nimble starts; Nimble looks again every minute while a bar is showing.

```json
{
  "version": 1,
  "updatedAt": 1780000000,
  "providers": {
    "claude": {
      "name": "Claude",
      "detail": "Max",
      "checkedAt": 1780000000,
      "limits": [
        { "name": "Session", "group": "session", "remaining": 82, "resetsAt": 1780009000, "windowSeconds": 18000 },
        { "name": "Weekly", "group": "week", "remaining": 40, "resetsAt": 1780350000, "windowSeconds": 604800 }
      ]
    },
    "codex": { "checkedAt": 1780000000, "error": "Signed out", "limits": [] }
  }
}
```

All times are Unix seconds.

| Field | Meaning |
| --- | --- |
| `version` | Must be `1`. Any other value counts as no reading. |
| `updatedAt` | When your script wrote the file. Optional, and not shown. |
| `providers` | An object keyed by a provider id. Providers appear in id order. |
| `name` | Optional. What the panel calls the provider; the id when missing. |
| `detail` | Optional. A short note beside the name, such as a plan. |
| `checkedAt` | When the provider was last checked. A provider without one counts as stale. |
| `error` | Optional. A message shown with the provider. With no limits it explains the missing reading. |
| `limits` | The provider's quota windows. Each needs a `name` and `remaining`. |
| `group` | Optional. A label for the kind of window, such as `session` or `week`. |
| `remaining` | The balance left, from 0 to 100. Values outside that are clamped. |
| `resetsAt` | When the window resets. |
| `windowSeconds` | How long the window lasts. |

A missing file, bad JSON, another `version` or no `providers` object all count as no reading. A provider or limit with the wrong shape is skipped, so one bad entry never hides the rest.

## Stale readings

A provider is stale when more than 15 minutes have passed since its `checkedAt`. Its limits dim, and the panel shows how long ago it was checked. The ring counts stale readings. If the lowest balance comes from a stale provider, the ring dims, dashes, and shows its age in place of the provider's name.

Your own job keeps the file fresh between clicks. Nimble does not refresh on a schedule.

## Pace

For a limit with both `resetsAt` and `windowSeconds`:

- **Pace** is 100 × (`resetsAt` − now) ÷ `windowSeconds`: the balance left if you used the limit evenly.
- **Behind** is pace minus `remaining`. A limit is behind pace when it is a point or more under its line.
- **Run-out** extrapolates the rate used so far. What you have used, spread over the time gone since the window began, projects when `remaining` reaches zero. A limit with no use yet, or a window that has just reset, has no run-out.

A limit without `resetsAt` or `windowSeconds` has no pace line and is never behind pace.

## Refresh

**Refresh** at the foot of the panel runs a command you set in **Bar → AI usage refresh command**. It is saved as `aiUsage.refreshCommand` in `settings.toml`:

```toml
[aiUsage]
refreshCommand = "~/bin/ai-usage --write"
```

The command runs through your shell, with the same time limit as a command key, only when you click Refresh. It never runs when the panel opens or on a schedule. Your script writes the file, and Nimble shows the new reading as soon as the file changes. The button is disabled with "Set a refresh command on the Bar page." until a command is set; select **Bar page** to open it. If the command cannot start or fails, the panel footer shows why.

The command is yours: it may reach the network or not, exactly as any command you configure in Nimble.
