# rbx-ops sessions

Player sessions, and what each client logged. Needs `universe:read`. A session is one player's connection to one server, from join to leave: its device, its lowest frame rate, its peak memory, how it ended.

```sh
rbx-ops sessions places --env prod
rbx-ops sessions query --env dev --since 1h --fps-below 20 --full
rbx-ops sessions logs 0f6c1a52-7b1e-4c55-9a43-1d2e3f4a5b6c --env dev --severity error
```

!!! warning "31 days back at most"
    Roblox searches sessions that started in the last 31 days only, so `--since` cannot reach further back.

`servers` reads an experience from the server side; this is the client side of the same investigation. A session names the server it ran on, and `sessions logs` ends with the `servers logs` command for it.

## rbx-ops sessions places

The places that had sessions in the last 30 days, most played first, with up to 100 played versions each.

```text
places with sessions (most played first)
  234567890123456  Main  versions 412, 407
```

`--json`:

```json
{ "schema_version": 1, "places": [ { "place_id": "234567890123456", "place_name": "Main", "versions": [412, 407] } ] }
```

## rbx-ops sessions query

Sessions newest first. Every filter is optional and they combine with AND; a repeated flag matches any of its values.

```text
STARTED (UTC)        SESSION     VER  DURATION  MIN FPS   MEMORY  DEVICE              EXIT
2026-11-09 11:20:11  0f6c1a52      5    3m 26s       34  1304 MB  Computer/Windows    ended

1 sessions, 1 matched
```

| Flag | Meaning |
| --- | --- |
| `--since <when>` | Started after: `30m`, `6h`, `2d`, `1w` back from now, or an RFC 3339 time. Default and maximum 31 days; `31d` is moved a minute inside the edge, which Roblox would otherwise refuse |
| `--until <when>` | Started before, same forms |
| `--version <n>` | Place version. Repeatable |
| `--session <id>` | Whole session id. Repeatable |
| `--job <id>` | Server job id, as `servers list --full` prints it. Repeatable |
| `--platform <kind>` | `phone`, `tablet`, `computer`, `console`, `vr`, `tv`, `web`. Repeatable |
| `--os <os>` | `unknown`, `android`, `ios`, `windows`, `osx`, `xbox`, `playstation`. Repeatable |
| `--exit <reason>` | `crashed`, `ended`, `active`. Repeatable |
| `--event <name>` | A custom analytics event the session fired. Repeatable, any one matches |
| `--funnel <name>` | A funnel the session took part in |
| `--step <n>` | Exact largest step reached in `--funnel` |
| `--fps-below <n>` / `--fps-above <n>` | Bounds on the session's lowest frame rate |
| `--memory-above <mb>` | Peak client memory at or above |
| `--ram-below <mb>` | Device RAM at or below |
| `--longer-than <d>` / `--shorter-than <d>` | Bounds on the duration (`30s`, `5m`, `1h`) |
| `--with-support-request` | Only sessions with a player support request |
| `--with-microprofiler` | Only sessions with a MicroProfiler capture |
| `--with-scene-analysis` | Only sessions with a Scene Analysis capture |
| `--full` | Whole session ids, which `logs` needs |
| `--csv` | Every field Roblox returns, as CSV. Lists are joined with `;` |
| `--json` | One JSON document. Not with `--csv` or `--full` |

`--env` alone searches every place of the universe. `--place <name>` or `--place-id <id>` narrows to one place; `--place-id` can be repeated.

`MIN FPS` is the lowest frame rate measured during the session, not an average, so `--fps-below 20` finds the sessions that dropped under 20 at least once. The MicroProfiler and Scene Analysis captures are only flagged: the API does not serve them.

!!! note "At most 500"
    Roblox returns at most 500 sessions and no next page. The footer and `totals.matched` say how many matched; narrow the window or the filters to see the rest. `matched` is exact up to 10,000.

#### `--json`

```json
{
  "schema_version": 1,
  "start_time": "2026-11-09T10:20:00Z",
  "truncated": false,
  "totals": { "returned": 1, "matched": 1, "matched_is_lower_bound": false, "crashed": 0 },
  "sessions": [
    {
      "session_id": "0f6c1a52-7b1e-4c55-9a43-1d2e3f4a5b6c",
      "first_session_id": "0f6c1a52-7b1e-4c55-9a43-1d2e3f4a5b6c",
      "place_id": "234567890123456",
      "place_name": "Main",
      "place_version": 5,
      "job_id": "aba9aeae-bc55-49c8-bb0e-6363ee6ba820",
      "platform": "Computer",
      "os": "Windows",
      "client_version": "0.746.0.7461267",
      "exit": "ended",
      "crashed": false,
      "active": false,
      "started_time": "2026-11-09T11:20:11.385+00:00",
      "stopped_time": "2026-11-09T11:23:37.584+00:00",
      "duration_ms": 206199,
      "min_fps": 34.33881,
      "min_fps_time": "2026-11-09T11:20:11.694+00:00",
      "memory_mb": 1304,
      "memory_ratio": 0.0798,
      "memory_time": "2026-11-09T11:23:37.584+00:00",
      "device_ram_mb": 16332,
      "events": ["SessionStart", "Survived60s"],
      "funnels": [ { "funnelName": "Onboarding", "step": 1, "stepName": "Spawned" } ],
      "has_session_log": true,
      "has_microprofiler": false,
      "has_scene_analysis": false
    }
  ]
}
```

| Field | Meaning |
| --- | --- |
| `start_time`, `end_time` | The window the query used. Absent when Roblox's default applied |
| `truncated` | More sessions matched than came back |
| `totals.matched` | Sessions matching, as Roblox counts them. Absent if it did not say |
| `totals.matched_is_lower_bound` | `matched` is Roblox's cap of 10,000: there are at least that many |
| `sessions[].first_session_id` | First session of a reconnect chain; equal to `session_id` otherwise |
| `sessions[].exit` | `crashed`, `ended` or `active` |
| `sessions[].min_fps` | Lowest frame rate measured. Absent when never measured |
| `sessions[].memory_ratio` | Peak memory as a fraction of device RAM: `0.08` is 8 %. Roblox names it a percentage |
| `sessions[].funnels` | Largest step reached per funnel, in Roblox's field names |
| `sessions[].support_request_ids` | Absent when there is none |

Fields Roblox sent as `null` are absent.

```sh
rbx-ops sessions query --env prod --since 1d --exit crashed --json \
  | jq -r '.sessions[] | "\(.started_time) \(.platform)/\(.os) \(.session_id)"'
```

## rbx-ops sessions logs

`rbx-ops sessions logs <session_id>`

What the client logged during one session, oldest first. The session id is all it takes: the place and the server are read from the session. Stack traces are never truncated, and a line Roblox folded duplicates into says how many.

```text
11:20:13  error    Players.Player1.PlayerGui.Tutorial.Guide: attempt to index nil with 'Parent'
11:20:14  warn     A new version of TopbarPlus (v3.5.0) is available

2 lines for session 0f6c1a52-7b1e-4c55-9a43-1d2e3f4a5b6c
server side: rbx-ops servers logs aba9aeae-bc55-49c8-bb0e-6363ee6ba820 --universe-id 9876543210 --place-id 234567890123456 --version 5
```

| Flag | Meaning |
| --- | --- |
| `--severity <s>` | `output`, `info`, `warn`, `error` |
| `--search <text>` | Lines containing this text, case-insensitive. Matched by Roblox over the whole log |
| `--limit <n>` | Lines (default 200, at least 1) |
| `--csv` | CSV, stack traces quoted |
| `--json` | One JSON document. Not with `--csv` |

A truncated id, as the table prints it, is refused here and in `query --session` and `--job`: pass the whole one from `query --full`. A session from another universe is an error rather than an empty log, so check `--env` when it says the session is not found.

#### `--json`

```json
{
  "schema_version": 1,
  "session_id": "0f6c1a52-7b1e-4c55-9a43-1d2e3f4a5b6c",
  "place_id": "234567890123456",
  "job_id": "aba9aeae-bc55-49c8-bb0e-6363ee6ba820",
  "place_version": 5,
  "severity_filter": "error",
  "limit": 200,
  "limit_reached": false,
  "totals": { "returned": 1, "errors": 1 },
  "lines": [
    {
      "time": "2026-11-09T11:20:13.8Z",
      "severity": "error",
      "severity_code": 3,
      "error": true,
      "message": "Players.Player1.PlayerGui.Tutorial.Guide: attempt to index nil with 'Parent'",
      "repeated": 2
    }
  ]
}
```

`severity_filter` and `search` appear when given. `limit_reached` is true only when the log goes on past `--limit`. `stack_trace` is absent when the line had none, `repeated` when Roblox folded no duplicates into it, `rate_limited` when it dropped no lines after it. No logs gives an empty `lines` and exit 0.
