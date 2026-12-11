# The Quiver guide

This guide explains everything in Quiver, on a Mac or a Windows PC, from putting a scorebug on air for the first time to designing graphics of your own. You don't need any experience with broadcast graphics. Each new word is explained the first time it comes up, and they're all in [Words to know](#words-to-know) below.

![The Show tab, with the scorebug and a lower third on air](images/show-tab.png)

## Where to start

- **New to Quiver?** Read [Getting started](01-getting-started.md), then [Game day](02-game-day.md) and [Running the show](03-running-the-show.md). That's enough to run a game.
- **Getting the graphics into vMix, OBS, an ATEM or a stream?** [Outputs](04-outputs.md).
- **Want the scorebug to follow the gym's scoreboard by itself?** [The scoreboard reader](05-scoreboard-reader.md).
- **Making your own graphics?** Start with [Designing graphics](06-designing-graphics.md), a step-by-step course. The [designer reference](07-designer-reference.md) has every setting.
- **On Windows?** Every chapter gives the Windows steps next to the Mac ones. [Quiver on Windows](10-windows.md) covers installing, which PC to use, and problems that only come up on a PC.
- **Using Quiver on more than one computer?** Sign in and turn on sync: [Your account and sync](11-account-and-sync.md).
- **Running the show from another computer, or from two at once?** Turn on [Web control](12-web-control.md) and open Quiver in a web browser.

## Contents

1. [Getting started](01-getting-started.md): install the app, find your way around the window, put your first graphics on air.
2. [Game day](02-game-day.md): teams and their roster spreadsheets, keeping score in basketball, football, baseball and softball, the scorebug, and keeping score from a phone or a Stream Deck.
3. [Running the show](03-running-the-show.md): the rundown and buttons, taking graphics on and off air, layers and channels, Take IDs and the keyboard, adding and changing graphics, and graphics from a team's roster.
4. [Outputs](04-outputs.md): sending the graphics out over NDI, SRT, RTMP or HDMI.
5. [The scoreboard reader](05-scoreboard-reader.md): reading the score off the gym's scoreboard with a camera.
6. [Designing graphics](06-designing-graphics.md): a step-by-step course, from an empty scene to a finished lower third, with live game data, fields to fill in and animation.
7. [Designer reference](07-designer-reference.md): every tool, setting and shortcut in the designer, plus the game data, conditions and filters you can use.
8. [Built-in templates](08-templates.md): every graphic that comes with the app, and what you fill in for each.
9. [Settings and troubleshooting](09-settings-and-troubleshooting.md): phone control, NDI, updates, and what to do when something isn't working.
10. [Quiver on Windows](10-windows.md): installing and updating the Windows version, which PC to use for running all four channels at once, what's different on a PC, and fixing problems that only come up there.
11. [Your account and sync](11-account-and-sync.md): signing in to your Artemis AV account (if you want to), and keeping your graphics, scenes and teams the same on all your computers.
12. [Web control](12-web-control.md): running Quiver from a web browser on other computers on your network, while the graphics go out from the computer running it.

## Words to know

- **Graphic**: Anything you put over the video, like the scorebug, a player's name, a halftime score or a sponsor's logo.
- **Template** (or **scene**): The design a graphic is made from. It sets where everything goes, the colors, the fonts and the animation. A template is filled in to make a graphic: the "Name and title" template becomes "Coach Dana Price" and "Jordan Smith, team captain". The Show tab says *template* and the Design tab says *scene* (as Ross XPression does). They're the same thing.
- **Field**: A blank in a template that you fill in for each graphic, like a name and a title. The designer *publishes* a field to make it a blank.
- **Game data**: Numbers and names the app fills in by itself from the Game tab, like team names and colors, the score, the clock and the period. Graphics that show game data update on air as the game goes.
- **Scorebug**: The bar with the teams, the score and the clock, usually along the bottom of the picture.
- **Lower third**: Text in the lower part of the picture, like a name and title, a headline or a score update.
- **Full screen**: A graphic that fills the picture, like a matchup before the game, the halftime score or a starting lineup.
- **Bug** (or **corner bug**): A small graphic in a corner, like a sponsor's logo, "LIVE" or a clock.
- **Ticker**: A line along the bottom of the picture with scores or news, crawling across or flipping from one line to the next.
- **Layer**: One of six places a graphic goes (scorebug, corner bug, second bug, ticker, lower third and full screen). Each layer shows one graphic at a time, and higher layers are in front of lower ones.
- **Channel**: One of four separate sets of layers, **CG 1** to **CG 4**. Each graphic goes to a channel, and each output shows one, so the stream and a videoboard can show different graphics at the same time. Everything is on CG 1 unless you use more.
- **Rundown**: The list of graphics you plan to put on air during the game, in order.
- **Roster**: A team's list of players. Quiver can read it from a spreadsheet, so player graphics and starting lineups fill themselves in.
- **Cue** (the **cued** graphic): The graphic that **Take** puts on air next. It's highlighted in the rundown and shown in **Preview**.
- **Take**: Put a graphic on air. **Clear** takes it off.
- **On air** (or **program**): What the outputs are sending out right now.
- **Take ID**: A number every graphic has. Type it and press Enter to cue that graphic (XPression calls this Fast Recall).
- **Output**: A picture Quiver sends out, over the network (NDI, SRT, RTMP) or to a display (HDMI).
- **Transparency** (or **alpha**): The see-through parts of the graphics, where your video shows through. In the app, a gray checkerboard means "see-through".
- **Key**: How a video switcher lays graphics over video. A switcher with a *fill and key* input gets the picture on one cable and a black-and-white "key" (white where the graphics are) on another.
- **NDI, SRT, RTMP, HDMI**: Ways of sending video, explained in [Outputs](04-outputs.md).
- **Binding**: Text in curly brackets, like `{game.home.score}`, that fills in with live data when the graphic is on air.
