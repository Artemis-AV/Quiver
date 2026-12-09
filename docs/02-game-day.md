# Game day

The **Game** tab has everything for the game itself: the sport, the teams, the score, the clock, and how the scorebug looks. Every graphic in the show reads its team names, colors, logos and numbers from here, so set this up first.

![The Game tab for basketball](images/game-basketball.png)

## Pick the sport

At the top left, **Sport** has four choices: **Basketball**, **Football**, **Baseball** and **Softball**. Each has its own buttons, and its own scorebug:

![The basketball, football and baseball scorebugs](images/scorebugs.png)

Switching the sport keeps the teams and the scores and swaps the buttons for the new sport's. When the scorebug in use is designed for another sport, it switches to the new sport's scorebug too. The phone page and the scoreboard reader follow the sport as well.

## The teams

Each team has a card: the home team on the left, the away team on the right.

- **Name**: click the box at the top of the card and type. The name goes on air when you press Return or click somewhere else. Long names shrink to fit on the graphics.
- **Color**: click the colored square to the right of the name. The team's color is used all over the graphics (its side of the scorebug, the stripe on a lower third), and text on top of it turns dark or light by itself so it's always readable.
- **Logo**: click the **+** square to the left of the name and choose a picture (a PNG with a see-through background looks best). Right-click it to remove the logo. Without a logo, the scorebug shows the first letter of the team's name instead.

Got home and away the wrong way round? **Swap sides** (under **Game**, at the bottom) swaps everything that belongs to a team: names, colors, logos, scores, fouls, timeouts and who has the ball, along with the scoreboard reader's boxes.

## Rosters from a spreadsheet

Player lower thirds, the Player spotlight and starting lineups can fill themselves in from each team's roster, kept in a spreadsheet. Quiver reads Excel workbooks (`.xlsx`, `.xlsm` and `.xls`), OpenDocument spreadsheets (`.ods`) and CSV files. Keep the roster up to date in the spreadsheet, and the graphics follow it, even on air.

### Setting up the spreadsheet

Give each team its own sheet (or its own file), with a row for each player and the column names in the first row. These are the columns Quiver uses:

| Column | What goes in it | Other names it knows |
| --- | --- | --- |
| **#** | The player's number. | *No.*, *Number*, *Jersey* |
| **Name** | The player's name. | *Player*, or separate **First** and **Last** columns |
| **Position** | *Guard*, *Forward*, *G* | *Pos* |
| **Grade** | *Senior*, *Junior* | *Class*, *Year*, *Yr* |
| **Height** | *6'2"* | *Ht* |
| **Details** | The line under the name on a Player lower third, like *Senior · Guard · 6'2"*. Leave this column out and Quiver puts it together from Grade, Position and Height. | *Info* |
| **Stat** | The stat on a Player lower third, like *14.0 PPG · 8.0 RPG*. | *Stats* |
| **Starter** | An **x** next to each starter (*yes* or *1* work too). | *Starters*, *Lineup* |

Other columns, like season stats and notes, can stay. A column named after one of a graphic's fields fills that field too (a **Heading** column fills the Player spotlight's heading, say), and the rest are ignored. Rows with neither a name nor a number are skipped, so blank rows are fine.

Quiver reads the file on this computer. A roster kept in Google Sheets or Numbers needs downloading or exporting as an Excel file first (Numbers saves its own kind of file, which Quiver can't read).

### Linking it to a team

1. On the **Game** tab, under the team's score, click **Link a roster…** and choose the spreadsheet.
2. If it's a workbook with more than one sheet, pick the team's sheet in the menu next to the file's name. Both teams can link the same workbook, each with its own sheet.

![A team's card with its roster linked: the file, its sheet, and what was read](images/rosters-game.png)

The team's card then shows the file, the sheet, and what was read (*15 players, 5 starters*). Click the file's name to open it, **Change…** to link a different file, or **×** to unlink it (graphics keep what they say).

Quiver reads the spreadsheet again each time it's saved, and linked graphics change within a second, on air too. When the starting lineups come in, put an **x** next to each starter and save (**⌘S** on a Mac, **Ctrl+S** on Windows). If a save can't be read (say, a sheet was renamed), the team's card says what's wrong in red, and the graphics keep the last roster that could be read.

For a doubleheader, keep one workbook with a sheet for each team, and switch both teams' sheets between games.

To put players on air, see [Graphics from a roster](03-running-the-show.md#graphics-from-a-roster).

## Basketball

- **+1**, **+2**, **+3** add points; **−1** takes one away (for a mistake). **Set score…** types in the score directly.
- **Fouls**: **−** and **+** count team fouls. When a team commits its fifth foul of the period, the other team is in the bonus: a **BONUS** badge appears on the other team's card (and on the scorebug, when fouls are showing). Fouls go back to zero when the period changes; **Reset fouls** does it by hand.
- **Shot clock**: **30**, **24** and **14** set the number the scorebug shows, and **Off** hides it. These buttons don't count down by themselves; for a running shot clock, read it off the gym's shot clock with the [scoreboard reader](05-scoreboard-reader.md).

## Football

![The football buttons](images/game-football.png)

- **+6** (a touchdown), **+3** (a field goal), **+2** (a safety or a two-point conversion), **+1** (the kick after a touchdown) and **−1**.
- **Has the ball**: click it under the team that has possession. A small football appears next to that team's name on the scorebug. Click it again to take it away.
- **Timeouts**: each team starts with three, shown as three bars under the team's name on the scorebug. **−** uses one, **+** gives one back. **Reset timeouts** (at the bottom) gives both teams all three back for the second half.
- **Down**: **1st** to **4th**, or **—** for no down (on a kickoff, say).
- **To go**: **−** and **+** change the yards to go, and **Goal** makes it *& Goal*. Picking a down when there's no distance yet sets it to 10.
- **1st & 10**: a new set of downs in one click.
- **Ball on**: the yard line, 1 to 50 (leave it empty to hide it).
- **Flag**: a flag on the play. The scorebug shows a flashing yellow **FLAG** where the down and distance go. Click again to take it away.
- **Play clock**: **40** or **25**, or **Off**. Like basketball's shot clock, it shows the number you click; read the stadium's play clock with the scoreboard reader for one that runs.

The scorebug shows the down and distance (*3rd & 7*) next to the clock, with the ball's yard line under it.

## Baseball and softball

![The baseball buttons](images/game-baseball.png)

Baseball and softball have no game clock. Instead:

- **+1** and **+2** add runs (**−1** takes one away; **Set runs…** types them in).
- **Inning**: **‹** and **›** go back and forward an inning. **▲ Top** and **▼ Bottom** pick the half. **Next half** goes to the next half-inning: top to bottom, then bottom to the top of the next inning.
- **AT BAT** marks the team that's batting: the away team in the top half, the home team in the bottom. The scorebug shows a small arrow next to its name.
- **Balls** and **Strikes**: click **Ball** or **Strike** for each pitch, and **Foul** for a foul ball (a foul is a strike, except it never makes the third). The lights show the count, and you can click a light to set the count directly. **New batter** puts the count back to 0-0.
  - A fourth ball is a walk: the count goes back to 0-0 for the next batter. (Put the runner on first yourself.)
  - A third strike is a strikeout: an out, and 0-0 for the next batter.
- **Outs**: **Out** adds an out (and starts the next batter at 0-0). The third out ends the half-inning: the next half starts with no outs, no count and nobody on base.
- **On base**: click a base on the diamond to put a runner there, and again to take them off. **Clear** empties the bases.

The scorebug shows the away team first (as baseball scorebugs do), then the inning with ▲ or ▼, the bases, the count (*2-1*) and the outs.

## The clock

Basketball and football have a game clock:

- **Start clock** starts it, and the button becomes **Stop clock**.
- **−1s** and **+1s** nudge it by a second, to match the gym's clock.
- **Set…** types in a time, like `4:30`.
- **Reset** puts it back to the start of a period (8:00 in basketball, 12:00 in football) and stops it.
- The period (or quarter) is under the clock, with **‹** and **›** to change it: 1st, 2nd, 3rd, 4th, then OT, 2OT and so on.

Under a minute, the clock shows tenths of a second (*59.8*), the way gym clocks do. It stops at 0.0.

## On the scorebug

The **On the scorebug** card changes what the scorebug shows and where it is:

- **Look**: which scorebug design to use, the standard one or the Slate, Glass, Edge or Ivory look ([pictures of them all](08-templates.md#looks)). The current sport's designs come first, and the other sports' are under **Other sports**. When you change the sport, the scorebug changes to the new sport's design in the same look. Designs you make yourself in the [designer](06-designing-graphics.md) show up here too.
- **Channel** (once you use more than one [channel](03-running-the-show.md#channels)): which channel the scorebug goes to, so which outputs show it.
- **Caption**: a line of text above the scorebug, like *Timeout Hornets*, *Senior night* or *Live from Prairie Creek*. Turn on **Show the caption** to put it on air. It slides up from behind the scorebug.
- **Fouls** (basketball) and **Shot clock** or **Play clock**: whether the scorebug shows them.
- **Bottom**, **Top**, **Middle**: where the scorebug sits in the picture.
- **Size**: makes the scorebug smaller or bigger (from half size to one and a half times).

## Putting the scorebug on air

The big button on the right puts the scorebug on air: **Put the scorebug on air**. It wipes in on the outputs, and the button turns red: **ON AIR — click to take it off**. The **Scorebug** button on the Show tab is the same switch, so you can use either.

Above it, **Output** shows exactly what the first output is sending (pick another output in the menu next to the heading, if you have several). It only shows a picture while that output is on (sending NDI, SRT, RTMP or to a display). Under the picture are the output's status lights: how many receivers are watching, and the frame rate going out.

## New game

At the bottom, under **Game**:

- **New game** starts over: in basketball, the scores, fouls, the period and the clock; in football, the scores, timeouts, downs, the quarter and the clock; in baseball and softball, the runs, the inning, the count, outs and runners. The teams stay. It asks first.
- **Swap sides** swaps the two teams (see [The teams](#the-teams)).
- **Reset fouls** (basketball) and **Reset timeouts** (football).

## Where the numbers come from

When the [scoreboard reader](05-scoreboard-reader.md) is on, the **Where the numbers come from** card lists each number with what's on air now. A green light means the number is coming from the gym's scoreboard; no light means it's coming from your buttons. For each number:

- **Auto**: the scoreboard's reading, and your buttons when there's no reading.
- **Buttons**: your buttons only, whatever the scoreboard says. Use it when a number on the board is hard to read, or wrong.

When the reader is off, everything comes from your buttons (and phones), and the card says so.

## Keeping score from a phone

Someone else can keep score on a phone or tablet, at the scorer's table, say, while you run the graphics.

1. Make sure the phone is on the same Wi-Fi network as the computer running Quiver. On Windows, Quiver also has to be allowed through Windows Defender Firewall on private networks, and the network set to private (see [Quiver on Windows](10-windows.md#phones-ndi-receivers-or-players-on-other-computers-cant-connect)).
2. Scan the code under **Score from a phone** on the Game tab with the phone's camera (or type the address under it into the phone's browser).
3. The phone shows the same buttons for the sport you're on, with a preview of the output at the bottom.

![The phone page for softball, football and basketball](images/phone.png)

Only someone with the link can change the score. To cut off everyone who has it (say, a link got shared too widely), go to **Settings → Phone control → New link**; then scan the new code. If phones can't connect at all, see [Settings and troubleshooting](09-settings-and-troubleshooting.md#phones-cant-connect).

## Stream Deck, Companion and scripts

The phone link's address also takes commands, so you can run the score and the show from a Stream Deck (with Bitfocus Companion's *Generic HTTP* module) or a script. Send a `POST` with a JSON body to the phone link's address with `/api/action`, `/api/show` or `/api/scoreboard` in front of `?key=…`:

```
http://<the computer's address>:18120/api/action?key=<the key from the phone link>
```

**Score and clock** (`/api/action`):

| What | JSON |
| --- | --- |
| Points | `{"type":"score","team":"home","delta":2}` (`-1` takes one away) |
| Set a score | `{"type":"set-score","team":"away","value":42}` |
| Fouls | `{"type":"fouls","team":"home","delta":1}` |
| Period | `{"type":"period","delta":1}` |
| Clock | `{"type":"clock","op":"toggle"}` (`op` can be `start`, `stop`, `toggle`, `reset`; `{"type":"clock","op":"set","value":"4:30"}`; `{"type":"clock","op":"adjust","seconds":-1}`) |
| Shot clock or play clock | `{"type":"shot-clock","value":"24"}` (`""` for off) |
| Scorebug on or off air | `{"type":"on-air","on":true}` |
| New game, reset fouls, swap sides | `{"type":"new-game"}`, `{"type":"reset-fouls"}`, `{"type":"swap-teams"}` |
| Football: timeouts | `{"type":"timeouts","team":"home","delta":-1}`, `{"type":"reset-timeouts"}` |
| Football: who has the ball | `{"type":"possession","team":"away"}` (`{"type":"possession"}` for nobody) |
| Football: down and distance | `{"type":"down","value":3}` (`0` for none), `{"type":"to-go","value":"7"}` (or `"Goal"`, `"Inches"`), `{"type":"first-down"}` |
| Football: ball on, flag | `{"type":"ball-on","value":"35"}`, `{"type":"flag","on":true}` |
| Baseball: a pitch | `{"type":"pitch","result":"ball"}` (or `"strike"`, `"foul"`) |
| Baseball: the count, outs | `{"type":"count","balls":2,"strikes":1}`, `{"type":"outs","delta":1}` |
| Baseball: runners | `{"type":"base","base":2}` (turns a runner on or off), `{"type":"clear-bases"}` |
| Baseball: innings | `{"type":"half-inning","delta":1}`, `{"type":"inning","delta":1}` |

**The show** (`/api/show`). Graphics can be named by their [Take ID](03-running-the-show.md#take-ids-and-the-keyboard):

| What | JSON |
| --- | --- |
| Take the cued graphic and move down | `{"type":"next"}` |
| Take a graphic | `{"type":"take","item":"12"}` (`{"type":"take"}` takes the cued one) |
| Take a graphic off air | `{"type":"off","item":"12"}` |
| On if it's off, off if it's on | `{"type":"toggle","item":"5"}` |
| Cue a graphic | `{"type":"cue","item":"12"}`, `{"type":"cue-next"}`, `{"type":"cue-previous"}` |
| Clear a layer | `{"type":"clear","layer":"lower-third"}` (`scorebug`, `bug`, `bug2`, `ticker`, `lower-third`, `fullscreen`) on every [channel](03-running-the-show.md#channels); add `"channel":2` to clear it on CG 2 only |
| Clear everything | `{"type":"clear-all"}`, or `{"type":"clear-all","channel":2}` for everything on CG 2 |

**Scorebug settings** (`/api/scoreboard`) take the same settings the Game tab changes, like `{"caption":"Timeout Hornets","show":{"caption":true}}` or `{"sport":"football"}`.

`GET /api/state?key=…` returns everything: the score, the show and the outputs' status.

Next: [Running the show](03-running-the-show.md).
