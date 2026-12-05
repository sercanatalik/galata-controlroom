# galata-controlroom

The operator's control room for galata: a macOS app that shows how each algo
and its runner stand, what it has made and done, and holds the switches that
enable, disable, pause and resume it and reset its paper account.

Everything it shows of an algo is read from galata-markets, and every control
is one request to galata-markets. The app keeps no state of its own about an
algo.

A second section, **Squawk**, plays the watcher's messages aloud as they
arrive. Its clips come from the voice service (`galata-voice`, in
galata-watcher), a second connection with a token of its own. Nothing about
an algo is ever sent there.

```text
+-- algos ---------+-- a1 ---------------------- [pause] [power] [reset] --+
| (o) a1  Running  |  s1 . paper/p1 . run r1 . market data 3 s ago         |
| (!) a2  Not rep. |  +--24 hours--+ +--1 week--+ +--1 month--+ +--All--+  |
| ( ) a3  Disabled |  +------------+ +----------+ +-----------+ +-------+  |
|                  |  Holding now / Activity / Past trades / Changes       |
+------------------+-------------------------------------------------------+
```

## Build and run

```sh
cargo run -p galata-controlroom          # the app
cargo test --workspace                   # core tests and headless window tests
./scripts/bundle-macos.sh                # target/bundle/Galata Controlroom.app
```

The toolchain is pinned in `rust-toolchain.toml`. The app runs on macOS.

| Variable | Effect |
|---|---|
| `GALATA_CONTROLROOM_DIR` | Keep the settings file in this directory instead of the system's application data directory. |
| `GALATA_CONTROLROOM_SIZE` | Open the window at this size, for example `1100x700`. |

## Connecting

Open Settings (the gear, top right) and enter:

- **Address**: where galata-markets answers, for example `http://100.64.0.1:8780`.
- **Token**: the `controlboard` client's token, the one galata-desk uses.

The address is kept in the settings file. The token is kept in the macOS
Keychain under the service `dev.galata.controlroom`; it is in no file and is
not shown again after saving. Remove deletes it from the keychain.

The **voice service** is set in the same page, apart from galata-markets:
its address (for example `http://100.64.0.1:8795`) and its own token, kept in
the keychain as `voice-token`. The page also chooses whether a market update
names three movers or five; that choice is sent to the voice service. The
footer states each connection separately. Without a voice service, or with
one that refuses the token or does not answer, Algos works as before and
Squawk says why it has no clips.

When the app cannot show the algos it says which of these is the cause:

| What it says | Cause |
|---|---|
| galata-markets is not connected | No address or no token is saved. |
| galata-markets refused the token | The token is not the `controlboard` client's, or it was replaced. |
| galata-markets is not answering | The address is wrong or galata-markets is stopped. The app retries every 3 s. |

## The Algos section

The app reads galata-markets every 3 seconds. If a read fails, the last
figures stay on screen under a notice that says how old they are.

**The list** names every algo with one state, each with its own shape as well
as its colour:

| State | Meaning |
|---|---|
| Running | Enabled, and its runner reports that it follows the record. |
| Starting | Enabled, and its runner reports but is not yet running. |
| Paused | Enabled and paused: it may only reduce its position. |
| Disabled | Its record is disabled. |
| Not reporting | Enabled, and its runner's status is old or absent. Needs attention. |
| Failed | Its runner reports a failure. Needs attention. |

The section opens on the first algo that needs attention.

**The detail** of the chosen algo shows:

- what its runner last said: run, phase, age of market data, last order, last failure;
- PnL for 24 hours, 1 week, 1 month and all time, each with realised, fees and
  funding. All time is the current epoch for a paper account and the whole
  history for a real one;
- what it holds now;
- activity by period: fills, orders placed, orders refused, and whatever
  counters the algo declares (stops, trims and so on). A count galata-markets
  cannot state reads `unknown`, never zero;
- past trades by period, 25 at a time, and a paper account's earlier epochs;
- the changes made to its record, with who made them.

## The Limits and Params tabs

The detail has three tabs: **Overview** (all of the above), **Limits** and
**Params** (`add-algo-params`).

**Limits** shows the algo's defaults and gross with what its positions are
worth together, then each asset class of its scope with its per-order and
per-instrument figures, marked as the class's own or the default, and under
each class its instruments with what each holds against its cap. A holding at
85% of its cap or more is marked "near its cap".

![The Limits tab](docs/shots/tab-limits.png)

**Params** is drawn from the declaration the algo's runner reported, by group:
each param's value in use, default, allowed values, how it is set (for the
algo, per class, per instrument), when a change reaches it (live, or at its
next start) and which way is riskier. A value set on the record is drawn
brighter than a default. The app knows no param by name.

![The Params tab, editing](docs/shots/tab-params-edit-1.png)

**Editing.** Edit limits / Edit params turns each figure into a field: a number
with its unit, on/off, or a choice. Each changed field says what it will do:

| Says | When |
|---|---|
| less risk · applies now | The algo is enabled and the change lowers risk. |
| less risk · saved now, used from the next start | As above, for a param read at start. |
| taken now, used from its next enable | The algo is disabled. |
| riskier · needs the algo disabled | The change raises a figure or a param's risk, or the param has no safer direction. |
| Outside the allowed … | Not a value the declaration takes. Review cannot be chosen. |

"Use default" empties a field, which clears its value. **Review changes**
confirms, as current → new, what may go now, and says which resting orders a
lowered limit cancels. What needs the algo disabled is offered next as one
sequence: disable it, make the change, and enable it again (a choice in the
dialog). Each step is reported in place; one that fails stops the rest.

![The Limits tab, editing](docs/shots/tab-limits-edit-1.png)

The tab also says when params cannot be shown: its runner has never reported
(start its container; it reports while disabled), its runner predates params,
or it declares none. Stored values its newest declaration no longer takes are
listed, with the default said to be in use, each with Remove. A live change
galata-markets has but the runner does not yet report reads "saved, not yet
followed".

| Change | Request |
|---|---|
| Limits | `PUT /v1/algos/{name}/limits`, the limits whole |
| Params | `PUT /v1/algos/{name}/params`, `{set, clear}` |

## The controls

Each control opens a confirmation that says what will happen. Confirming sends
one request. The strip under the controls says what galata-markets answered.

| Control | Request | Effect |
|---|---|---|
| Pause | `POST /v1/algos/{name}/pause` | The algo may not open or add to a position. Its resting orders that would add are cancelled; orders that only reduce stay. Nothing is closed. Only an enabled algo is paused. |
| Resume | `POST /v1/algos/{name}/resume` | The algo may open and add again. Resuming places nothing. |
| Disable | `POST /v1/algos/{name}/disable` | Its resting orders are cancelled. Positions are kept. A pause is cleared. |
| Enable | `POST /v1/algos/{name}/enable` | The algo may place orders once its runner follows. |
| Reset PnL | `POST /v1/paper/accounts/{alias}/reset` | The paper account starts a new epoch, flat, with the starting cash typed in the dialog. Earlier epochs stay readable. Available only for a paper account whose algo is disabled. |

After a switch, the app waits for the runner's own status to agree with the
record and says when it does. If no runner is reporting, it says that none
confirms the switch.

Outcomes to act on:

- **A cancel was not acknowledged**: the named orders may still rest. Check them.
- **galata-markets did not answer**: the change may or may not have gone
  through. The app sends nothing again; check the algo before repeating.
- **galata-markets refused**: its reason is shown as it gave it.

## The Squawk section

![Squawk](docs/shots/squawk.png)

Clips play while the app is open, whichever section is showing.

| Topic | How it is played |
|---|---|
| risk | At once, stopping any other clip, a replay included. What it stopped does not resume. |
| ops, algos | Each in turn, in order of arrival. |
| markets, book | Only the latest: a newer clip replaces an older one still waiting. |

- **Topics**: a switch each, and Mute all, which switches every topic off and,
  used again, back to what they were. A clip of a topic that is off is listed,
  not played.
- **Speaking**: the message as written and as spoken, and how far through.
  Previous, Pause, Skip, Clear queue, Mute and the volume. With the sound
  muted, clips pass through as if heard.
- **Today**: each entry with one state, shown by a shape and a word as well as
  a colour: Speaking, Next, Spoken, Replaying, Replaced, Skipped, Unspoken,
  Topic off, Missed, No clip. Choosing an entry plays it again; new clips then
  wait, except risk, until it ends or Back to live is used.
- **After a gap** (the Mac slept, the app was closed, the voice service could
  not be reached): only risk clips under ten minutes old are played. The rest
  are listed as Missed and a notice gives the span and the count per topic.
- **Voice service**: how long ago the feed was read, both models' states, how
  many of today's summaries used stored phrases, and how many messages could
  not be read out.

Entries handled in an earlier launch are listed by what the service says of
them (spoken, unspoken, no clip): their state then is not kept.

## What the app keeps

`settings.json` in `~/Library/Application Support/galata-controlroom`, mode
600, holds exactly:

```json
{"v": 1,
 "markets_url": "http://100.64.0.1:8780",
 "voice_url": "http://100.64.0.1:8795",
 "squawk": {"off": ["book"], "volume": 60, "last_entry": 300}}
```

the two addresses, the topics switched off, the volume and the number of the
last entry handled, so a reopened app asks only for what follows it and never
plays an entry twice. No token, clip, script or message text is written to
disk: tokens are in the keychain, and a clip is fetched into memory and played
from there.

## Layout

| Path | Holds |
|---|---|
| `crates/galata-controlroom-core` | No UI: the galata-markets client and models, the state of an algo, the reader, the voice service's client and feed, Squawk's playback rules, the settings file, the keychain. |
| `crates/galata-controlroom` | The window: shell, settings, the Algos and Squawk sections, the audio player, dialogs. |
| `assets` | Fonts, the theme, the logo, icons. |

## Screenshots without a screen

Built with the `shot` feature, the app renders its window offscreen to a file
and quits. Its secrets are then kept in memory, so it never reads the keychain.

```sh
GALATA_CONTROLROOM_SHOT=/tmp/algos.png GALATA_CONTROLROOM_SHOT_STATE=demo \
  cargo run -p galata-controlroom --features shot
```

`GALATA_CONTROLROOM_SHOT_STATE` is a comma-separated list: `demo` shows
synthetic algos in every state; with it, `algo=<name>`,
`dialog=pause|resume|disable|enable|reset`,
`report=done|unacked|unknown|refused`, `old=1`, and `tab=limits|params` with
`edit=1` for an edit in progress; `settings=1` opens Settings. `squawk=1`
shows Squawk with invented entries; no voice service is read and no sound is
made.

## Provenance

The theme, fonts, logo, the UI helpers, the dialog frame, the settings store,
the keychain module, the address rule and the screenshot renderer were copied
from galata-desk at commit `98581fe` and then changed: primary buttons are
neutral, and each algo state has its own shape. The desk's `grid.rs` was not
copied; the tables here are small and laid out by hand.

The control icons are from Lucide (`assets/icons/LICENSE-LUCIDE`).

## Licence

MIT. See `LICENSE-MIT`.
