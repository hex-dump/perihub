# Game lighting in vendor software

Reviewed 2026-12-05 using public vendor SDK and support material. A linked profile
selects settings saved by the user. An SDK integration can update lighting as
game state changes. The two mechanisms can coexist in the same vendor app.

## SteelSeries GG / GameSense

- **Effects and discovery.** The game or companion app sends named events and
  values to Engine. It may register an event for user configuration or bind a
  default handler in JSON. Engine renders the bindings, and users can override
  JSON defaults. SteelSeries also documents GoLisp handlers. A client reads
  `address` (host and port) from Engine's `coreProps.json` in the documented
  Windows or macOS location. Registering or binding an event registers the game
  implicitly. Optional `game_metadata` supplies the display name and developer.
  [Events and discovery](https://github.com/SteelSeries/gamesense-sdk/blob/master/doc/api/sending-game-events.md) ·
  [JSON handlers](https://github.com/SteelSeries/gamesense-sdk/blob/master/doc/api/writing-handlers-in-json.md) ·
  [SDK index](https://github.com/SteelSeries/gamesense-sdk)
- **Controls, priority and return.** Engine Apps has integration toggles.
  Configuration depends on the integration. SteelSeries documents editable
  effects for League of Legends and fixed triggers for Rainbow Six Extraction.
  The first event activates GameSense. `stop_game` or inactivity returns Engine
  to its default behavior. The default timeout is 15 seconds, configurable from
  1 to 60 seconds, and a heartbeat renews it. SteelSeries documents PrismSync
  overriding Audio Visualizer in particular. The sources give no general rule
  for competing GameSense apps or for which lighting layer reappears in every
  configuration. [League integration](https://techblog.steelseries.com/2020/07/23/new-in-3.18.0.html) ·
  [Rainbow Six integration](https://steelseries.com/en-jp/blog/custom-rgb-lighting-effects-rainbow-six-extraction-gamesense-engine-663) ·
  [GameSense lifecycle](https://github.com/SteelSeries/gamesense-sdk/blob/master/doc/api/sending-game-events.md) ·
  [PrismSync conflict](https://support.steelseries.com/hc/en-us/articles/48541434615565-Audio-Visualizer-Not-Working)
- **Linked profile.** Library Apps detects games or accepts manual additions.
  On supported devices, QuickSet watches the linked executable, applies the
  assigned profile on launch and returns to the default setup when the game
  closes. This is a separate lifecycle from GameSense.
  [QuickSet and Library Apps](https://support.steelseries.com/hc/en-us/articles/40968043630477-What-are-QuickSet-and-Library-Apps-in-SteelSeries-GG)

## Razer Synapse / Chroma

- **Effects and discovery.** The game or app designs and plays animations or
  sends effects or colors through the SDK. Razer's newer WYVRN SDK is a
  separate integration path and the standalone Chroma SDK receives limited
  maintenance. For Chroma REST v4, a GET at the published local service address
  queries the SDK version. A POST with app metadata returns a session URI.
  Native Windows clients use the Chroma SDK runtime. Razer's C++ guide documents
  DLL signature validation in its plugin. Synapse 4 also offers user-selected
  Quick Effects and Advanced Effects authored in the Chroma app. Linked Games
  associates a device profile or Chroma effect with a game.
  [Chroma SDK scope](https://doc.wyvrn.com/docs/chroma-sdk/) ·
  [REST reference](https://assets.razerzone.com/dev_portal/REST/html/index.html) ·
  [C++ guide](https://doc.wyvrn.com/docs/chroma-sdk/chroma-cpp-sdk/) ·
  [Synapse 4 lighting](https://mysupport.razer.com/app/answers/detail/a_id/13834) ·
  [Linked Games](https://mysupport.razer.com/app/answers/detail/a_id/9641)
- **Controls, priority and return.** The Chroma app has a global toggle and
  individual app toggles. The user can drag entries in the App Priority List.
  The highest-priority applicable app takes control, and launching a higher
  priority integration preempts the current one. REST releases a session on
  DELETE to its instance URI or expires it after 15 seconds of inactivity by
  default. The native guide shows teardown with `UnInit`. Focus rules and
  exact selection of the next app or restored Synapse profile after release
  are unspecified.
  [Chroma app guide](https://dl.razerzone.com/master-guides/RazerChromaApp/RazerChromaApp-en.pdf#page=7) ·
  [REST timeout](https://assets.razerzone.com/dev_portal/REST/html/index.html) ·
  [REST teardown](https://assets.razerzone.com/dev_portal/REST/html/md__r_e_s_t_external_02_uninit.html) ·
  [Native lifecycle](https://doc.wyvrn.com/docs/chroma-sdk/chroma-cpp-sdk/)

## Logitech G HUB / LIGHTSYNC

- **Effects and discovery.** The user makes or selects LIGHTSYNC effects in
  G HUB, including presets, Freestyle and animations. Developers can deliver
  gameplay effects through the LED Illumination SDK. G HUB can scan for installed
  games and accepts manual app additions for profiles. That scan documents
  profile discovery. The public SDK landing page describes game-authored effects
  but supplies no client discovery, transport or arbitration details.
  [LIGHTSYNC guide](https://www.logitechg.com/en-us/software/guides/lightsync-rgb) ·
  [G HUB support](https://support.logi.com/hc/en-in/articles/26234770570775-Getting-Started-Logitech-G-HUB) ·
  [LED Illumination SDK](https://www.logitechg.com/en-us/programs/developer-alliance)
- **Controls, priority and return.** Profile Switching can be disabled for an
  individual game. Persistent Profile locks an entire profile across apps,
  while the LIGHTSYNC lock keeps the same effects across profiles. G HUB has a
  Desktop app and default profiles. The cited G HUB material leaves SDK client
  priority, restoration after a game releases SDK lighting and the interaction
  between the LIGHTSYNC lock and SDK writes unspecified. Windows Dynamic Lighting
  can take control for selected devices. Logitech also documents an illumination
  permission in the older Logitech Gaming Software, whose scope is that product.
  [Profile controls](https://support.logi.com/hc/en-in/articles/26234770570775-Getting-Started-Logitech-G-HUB) ·
  [LIGHTSYNC lock](https://support.logi.com/hc/en-hk/articles/360023205674-G-HUB-Lock-a-profile-s-LIGHTSYNC-effects-for-all-games-and-applications) ·
  [Windows Dynamic Lighting](https://www.logitechg.com/en-us/software/guides/lightsync-rgb) ·
  [Logitech Gaming Software manual](https://www.logitech.com/assets/51813/26/lgs-guide.pdf#page=14)

## Corsair iCUE

- **Effects and discovery.** Users create iCUE software profiles and can pick an
  executable under Linked App to activate a profile on launch. A public iCUE
  SDK client generates LED colors and connects through running iCUE via
  `CorsairConnect`. The SDK exposes session state and device discovery through
  enumeration and connection events. Corsair also offers separate event-based
  SDKs to partners. The linked-profile guide leaves profile selection on focus
  loss or simultaneous matches unspecified.
  [Linked profiles](https://help.corsair.com/hc/en-us/articles/360058672092-iCUE-How-to-Set-up-and-manage-profiles-in-iCUE-4-or-newer) ·
  [Public SDK reference](https://corsairofficial.github.io/cue-sdk/) ·
  [Partner SDKs](https://github.com/CorsairOfficial/cue-sdk)
- **Controls, priority and return.** iCUE has global iCUE SDK and Game SDK
  controls in 5.14 and newer, plus toggles per app or game and per device.
  Public SDK clients get shared lighting by default. Higher layers win
  (`CorsairSetLayerPriority`, iCUE defaults to 127 and shared clients to 128).
  Clients can request exclusive lighting per device, subject to settings and
  availability. On release of exclusive lighting, the API specifies that iCUE
  clears that client's colors and shows its own lighting again. The reference
  gives no tie-break for equal shared priorities in that API and no ordering
  between the public SDK and partner game integrations.
  [SDK controls](https://help.corsair.com/hc/en-us/articles/4406125301005-iCUE-How-to-Set-up-software-and-game-integrations-in-iCUE) ·
  [Layer priority](https://corsairofficial.github.io/cue-sdk/#corsairsetlayerpriority) ·
  [Exclusive release](https://corsairofficial.github.io/cue-sdk/#corsairreleasecontrol)

## Compatibility and conflicts

- **GameSense is the practical first candidate.** The documented local HTTP
  contract is enough for a limited independent receiver for cooperating
  clients that follow `coreProps.json` and use supported event and lighting
  bindings. Start with declarative RGB handlers and documented session
  lifetime. Each title's use of bundled handlers, GoLisp, vendor connectors or
  other capabilities limits coverage. The official Unity and Unreal clients
  are MIT-licensed. Those licenses cover the respective clients. The public
  GameSense documentation establishes interoperability inputs and supplies no
  blanket grant for redistributing GG assets.
  [Protocol and handlers](https://github.com/SteelSeries/gamesense-sdk) ·
  [Unity client license](https://github.com/SteelSeries/unity-gamesense-client#license) ·
  [Unreal client license](https://github.com/SteelSeries/gamesense-plugin-ue4#license)
- **Chroma REST is a narrower candidate.** A mock can exercise the documented
  REST session and selected lighting commands with an explicitly configured
  client. Real clients may use the published fixed HTTP or HTTPS address, the
  native SDK or WYVRN. REST coverage gives no evidence that those latter
  clients will work against a replacement. The vendor limits use of its SDK to
  Chroma-enabled devices and describes supported Razer, Windows Dynamic
  Lighting and partner device families. The public interface and integration
  documentation do not establish redistribution rights for the runtime or
  suitability for a generic cross-brand host. Verify terms before shipping a
  vendor component.
  [REST reference](https://assets.razerzone.com/dev_portal/REST/html/index.html) ·
  [Native SDK setup](https://developer.razer.com/works-with-chroma/setting-up/) ·
  [Razer SDK scope and limitations](https://developer.razer.com/chroma./) ·
  [WYVRN integration paths](https://doc.wyvrn.com/docs/chroma-sdk/)
- **Two kinds of conflict matter.** A compatibility service can collide with
  the official discovery file or local listening address. Independent RGB
  controllers can also contend for the same device, even with separate
  services. SteelSeries documents endpoint contention and Corsair lists G HUB
  among potential conflicts. Logitech documents delegation to Windows Dynamic
  Lighting. Vendor SDK priorities govern clients within their own host. They
  offer no shared arbitration across direct device writers.
  [SteelSeries troubleshooting](https://support.steelseries.com/hc/en-us/articles/48541434615565-Audio-Visualizer-Not-Working) ·
  [Corsair troubleshooting](https://help.corsair.com/hc/en-us/articles/360055923332-iCUE-How-to-fix-unwanted-RGB-lighting-changes-in-iCUE) ·
  [Logitech Dynamic Lighting](https://www.logitechg.com/en-us/software/guides/lightsync-rgb)

## Minimum implications for PeriHub

Keep profile switching and temporary game lighting as separate inputs to one
lighting owner per device. Make integrations opt-in with a per-app toggle and
a deterministic priority rule. Reapply the currently selected profile when the
last eligible session stops, expires or is disabled. A profile change while a
session is active should update the fallback.

Start with a loopback-only GameSense subset. Leave official discovery files and
listeners alone unless the user explicitly enables compatibility and there is no
conflict. Treat Chroma REST as an opt-in mock investigation. Validate discovery,
competing sessions, timeout and restore, and occupied endpoints using mocks or
replays before claiming title or device coverage.

## Rocket League and League of Legends: checked, not implemented

Checked 2026-12-10 as candidates for opt-in game events. Neither is implemented:
the official pages did not confirm, in the text available, that a third-party
local application may use the interface. They stay open until the points below
are settled.

- **Rocket League (Psyonix Stats API).** Psyonix's own patch notes confirm that
  a Stats API exists and that it changed recently: v2.72 (2026-08-04) "Stats API:
  Added WebSocket support, and commands can now be issued to the game to perform
  various actions. Full details will be published on the Rocket League website",
  and v2.76 (2026-09-22) fixed the `GoalScored` event in replays and made a match
  that ends in no contest report -1 as the winning team. The official
  page (`rocketleague.com/developer/stats-api`) answers automated requests with
  HTTP 403, so it could not be read in full. A web search returned excerpts of
  it: the feature "will open a tcp and/or web socket on the player's machine that
  emits gameplay data and events as well as ingests certain commands", with
  `PacketSendRate` (0 disables it, capped at 120), a TCP port (49123) and a
  WebSocket port (49124). The config file location, the message framing and
  formats and, above all, the terms of use were not confirmed from an official
  text. Unofficial references (community overlay projects) describe
  `<install dir>/TAGame/Config/DefaultStatsAPI.ini` read at game start, JSON
  messages with an `Event`/`Data` envelope and a `TAStatsAPI.ini` copy, and
  one of them reports a reset of the rate by a patch, so none of that is used. The v2.72
  command channel also means a local listener could issue commands to the game,
  which PeriHub would not use. Needed to go on: the official page read by the
  maintainer, confirming the terms of use, the keys and the transport.
  [v2.72 notes](https://steamstore-a.akamaihd.net/news/externalpost/steam_community_announcements/1840310314337696) ·
  [v2.76 notes](https://steamstore-a.akamaihd.net/news/externalpost/steam_community_announcements/1844751498216898)
  (Psyonix patch notes as published on Steam, read through Steam's public news API).
- **League of Legends (Live Client Data API).** Riot's documentation says the
  game client API is served over HTTPS at `https://127.0.0.1:2999`, is "only
  available locally for native applications", and uses a self-signed certificate
  that clients can validate with Riot's published root certificate
  (`riotgames.pem`; "LoL Game Engineering Certificate Authority", valid until
  2043-11-27, SHA-256 `CA:8C:9D:32:5B:4C:DC:46:4C:6C:94:A5:85:C8:5E:91:EC:23:D4:0B:A5:BF:3A:E2:82:2B:95:1A:4A:50:4E:A3`
  as read on 2026-12-10). The documented endpoints include `/liveclientdata/activeplayer`
  (health, level), `/playerlist` (death state), `/eventdata` and `/gamestats`;
  the published event sample lists `GameStart`, `ChampionKill`, `Multikill`,
  `Ace`, `TurretKilled` and others, and does not list a game result. No API key
  is described for it. The blocker is the policy page: its Product Registration
  section says "All products must be registered in, and audited by Riot Games
  through the Developer Portal", with no exemption for personal or
  non-distributed products and no sentence limiting that rule to products that
  use the web API or the League Client API. Its Game Integrity rules also forbid
  products that give an unfair advantage or use information not present in the
  game client; health and kill events the player already sees are within that,
  but the registration and audit apply to PeriHub as a distributed product. So
  shipping this needs PeriHub to be registered with Riot first (the maintainer's
  decision). When that is done, the plan is a loopback-only poll at a modest
  rate while the game process runs, TLS validated against the published root
  (not a global bypass), and no memory access or injection.
  [Game Client API](https://developer.riotgames.com/docs/lol#game-client-api) ·
  [Event sample](https://static.developer.riotgames.com/docs/lol/liveclientdata_events.json) ·
  [Root certificate](https://static.developer.riotgames.com/docs/lol/riotgames.pem) ·
  [General policies](https://developer.riotgames.com/policies/general)

## PeriHub implementation

This feature is **experimental**: compatibility is based on driver checks,
mocks and replays, with no live game or hardware confirmations yet. Feedback
is welcome on GitHub Discussions.

Enable **Game lighting**, select games and devices, then save. For
Counter-Strike 2 and Dota 2, PeriHub can create its own
`gamestate_integration_perihub.cfg` in a detected Steam installation. Restart
the game to load it. After changing the port, remove and reinstall the
outdated PeriHub file. Automatic installation leaves existing files alone.
Manual configuration is available for games outside the detected folders.

PeriHub binds to IPv4 loopback on a configurable port. GSI POSTs require the
token in PeriHub's game config. The optional GameSense route requires a
user-selected game ID and a client configured with PeriHub's address.
It handles metadata, HEALTH registration or binding, health events,
heartbeat, and removal. PeriHub draws its own health effect from the event
range. It never writes GG's `coreProps.json` or calls its listener. Clients
that require the official discovery path, vendor handlers or other events
have no confirmed compatibility. The GameSense ID selects a client and
provides no authentication against other native programs on the same host.

Recent GSI gameplay has priority over GameSense. Both have priority over
PeriHub's normal lighting and app presets on the devices picked. Profile
updates keep setting the fallback during the session, and mouse profile
switching continues independently. PeriHub gives each device back on menu or
spectating, disable, exit, or expiry (30 seconds for GSI and 15 for
GameSense). Read-only mode also releases game lighting before blocking
writes.

SteelSeries GG or Engine detection covers known process names and the usual
Windows installation and data directories, with three states shown on the
Game lighting page:

- **GG running**: PeriHub pauses only SteelSeries devices and gives up
  ownership without sending a restore frame to compete with GG. Razer,
  Corsair and Logitech devices keep following the game, and the
  GameSense-compatible interface stays off.
- **GG installed, not running**: Counter-Strike 2 and Dota 2 work normally
  on every picked device. The GameSense-compatible interface stays off,
  because GameSense games look for GG and may talk to it instead of PeriHub.
- **Without GG**: everything is available.

Only volatile colour paths (forgotten at power off) with a known way back
are in the allowlist:

- **SteelSeries Apex 3 TKL**: eight-zone RGB output reports; returns to its
  PeriHub lighting or active app preset.
- **First-generation SteelSeries Apex Pro, Apex 7, Apex 7 TKL and Apex 5**:
  direct lighting (`0x3A`) with one colour; returns to onboard lighting
  (`0x3B`). Their previous manual direct colours cannot be read back.
- **Razer mice and keyboards (experimental)**: custom frame with storage
  `0x00` (not saved to device memory); returns by resending the colour or
  effect PeriHub last sent. Offered only after PeriHub has sent a colour or
  effect to restore, and behind the "No warranty" box.
- **Logitech G213 (experimental)**: volatile colour command (never stored);
  returns by resending the lighting PeriHub last sent. Offered only after
  PeriHub has sent lighting to restore, and behind the "No warranty" box.
- **Corsair models confirmed by a tester (experimental)**: software mode
  with one colour on every LED and keep-alive; returns to hardware mode or
  PeriHub's previous experimental colour. Untested Corsair models are
  excluded because software mode requires a 15-second user confirmation that
  a game cannot ask for.

Logitech HID++ `0x8070`/`0x8071` devices (keyboards' host mode, mice's
onboard lighting) and other lighting drivers remain outside the allowlist.
