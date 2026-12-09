# Running the show

The **Show** tab is where you put graphics on air and take them off. It works like the graphics systems on TV trucks (it borrows its ideas from Ross XPression): you prepare graphics before the game, line them up, and take them one after another, from the mouse or entirely from the keyboard.

![The Show tab](images/show-tab.png)

From top to bottom:

- **Preview** (left) shows the graphic that **Take** puts on air next. Above it, *Next:* shows its Take ID and name.
- **Program** (right) shows what's on air: exactly what the outputs are sending. With more than one [channel](#channels) in use, it has a tab for each.
- The **show bar**: the **Take** button, **Clear all**, the Take ID box, **⌨ Keys**, and a light for each layer showing what's on air.
- The **Rundown** (left) and the **Buttons** (right): the graphics you've prepared.

## Layers

Every graphic goes on one of six **layers**. From the back to the front:

1. **Scorebug**
2. **Corner bug**
3. **Second bug**
4. **Ticker**
5. **Lower third**
6. **Full screen**

Each layer holds one graphic at a time. Taking a lower third while another is on air replaces it: the old one animates off as the new one animates on. Graphics on different layers stay on air together, so the scorebug, a sponsor bug, a ticker and a lower third can all be up at once. A full screen is in front of everything else.

The lights on the right of the show bar are the layers. A red light means something is on air there; hover over it to see what. Click a layer's **×** to clear just that layer.

Each template has a layer it normally goes on (a lower third goes on the Lower third layer), but you can change it for each graphic (see [Adding a graphic](#adding-a-graphic)). Putting a sponsor bug on the Second bug layer, for example, lets it stay up next to a LIVE bug on the Corner bug layer.

## Channels

Some games need two sets of graphics at once: the broadcast's graphics on the stream, and different ones on the gym's videoboard, say. Each set is a **channel**. There are four, **CG 1** to **CG 4**, named the way XPression names them (*CG* is short for *character generator*, the old name for a graphics machine).

- **Each channel has its own six layers.** CG 1 and CG 2 can each have a lower third on air at the same time, and clearing one doesn't touch the other.
- **Each graphic goes to one channel**: **CG 1** unless you pick another under **Channel** when you add or change it (see [Adding a graphic](#adding-a-graphic)). The scorebug's channel is on the [Game tab](02-game-day.md#on-the-scorebug).
- **Each output shows a channel.** You pick it on the [Outputs](04-outputs.md#whats-in-the-picture) tab, at the start of the output's **Graphics**. Several outputs can show the same channel, and one output can show two (CG 1's scorebug behind CG 2's graphics, say).

Everything starts on CG 1. While it's the only channel in use, the Show tab looks just as it does in the pictures above.

To set up a second channel:

1. On the **Outputs** tab, add an output for the second place (say, *Videoboard*), and pick **CG 2** in the menu at the start of its **Graphics**. Click **Add output**.
2. On the **Show** tab, add graphics with **Channel** set to **CG 2**. A new graphic starts on the channel the Program monitor is showing, so click Program's **CG 2** tab first and you won't have to change it each time.

With more than one channel in use, the Show tab shows where everything goes:

- Each rundown row and button has a colored tag for its channel: **CG 1** blue, **CG 2** purple, **CG 3** teal, **CG 4** orange. *Next:* above Preview has the cued graphic's tag too.
- **Program** has a tab for each channel. A red light on a tab means something's on air on that channel, and next to the tabs are the outputs that show the channel you're looking at. Click a tab to look at another channel. Taking a graphic switches Program to its channel, so you always see what you just put on air.
- The layer lights get a row for each channel. Click a channel's name to see it on Program, its **×** to take everything on that channel off air, and a layer's **×** to clear just that layer on that channel.
- **Clear all** (and **Shift −**) clear every channel.

![The Show tab with graphics on CG 1 and CG 2](images/show-channels.png)

## The rundown

The rundown is the list of graphics you'll take during the game, in the order you'll take them: the matchup before tip-off, the starting lineups, a coach's name, the halftime score, and so on.

One row is highlighted in green: the **cued** graphic, the one **Take** puts on air next. Each row shows:

- Its **Take ID** (the number on the left; see [Take IDs and the keyboard](#take-ids-and-the-keyboard)).
- Its name, and the template it's made from.
- Its layer, or **ON AIR** while it's on air. With more than one [channel](#channels) in use, its channel's tag is next to it.
- **↑** and **↓** to move it up and down the list, **✎** to edit it, and **Take** (or **Clear**, when it's on air).

With the mouse:

- **Click** a row to cue it (it shows in Preview).
- **Double-click** a row to take it right away.
- **Take** (the big red button) puts the cued graphic on air and cues the next one down the list, so you can click Take, Take, Take through the game.
- **Clear** on a row takes that graphic off air. **Clear all** takes everything off air.

## The buttons

The **Buttons** are graphics you turn on and off with a click, in any order: the scorebug, a sponsor bug, a LIVE bug, a ticker. Click a button to put its graphic on air (the button turns red and says *On air*); click it again to take it off.

The **Scorebug** button is always first. It's the same switch as **Put the scorebug on air** on the Game tab, and its **⚙** takes you to the Game tab, where its look and position are.

Every other button has a **✎** in its corner to edit it.

## Adding a graphic

1. Click **+ Add** next to **Rundown** (or next to **Buttons**).
2. Pick a template. They're grouped by type (lower thirds, full screens, tickers, corner bugs and scorebugs), and each shows how it looks with its sample text. [Built-in templates](08-templates.md) describes them all.

   To narrow the list, use **Type** and **Style** at the top. Each choice says how many templates it would show.
   - Pick a type, like **Lower thirds**, to see only those, grouped by style: the standard ones, then each [look](08-templates.md#looks).
   - Pick a style, like **Glass**, to see that look's graphics, grouped by type.
   - Pick both to see, say, just the Glass lower thirds. **All** takes a filter off again.

   **Custom**, when you've made scenes of your own in the designer, lists those. The picker keeps your choice for the next time you open it, and **Change template** opens it on templates of the same type as the graphic you're changing.

   ![Picking a template](images/show-picker.png)

3. Fill in its fields. The picture on the left shows the graphic as you type, with the real teams and score.

   ![Filling in a lower third](images/show-editor.png)

4. Click **Add** to add it to the end of the list, or **Add and take** to add it and put it on air right away.

The boxes in the editor:

- **Name in the rundown** (or **Name on the button**): what the rundown or button calls it. Leave it empty and it uses the graphic's own text (the name on a lower third, say).
- **Take ID**: its number. Leave it empty for the next free number.
- **Player** or **Players**, on the templates that can fill in from a team's roster: pick a player, or a team's starters, from a linked spreadsheet (see [Graphics from a roster](#graphics-from-a-roster)).
- Then the template's own **fields**: the blanks it has for you to fill in. What they look like depends on the field:
  - A box for a line of text, or a bigger box for **several lines** (a ticker's items, a lineup's players: one per line).
  - A number.
  - An on/off switch.
  - A menu of choices.
  - **Team**: the two teams' names to pick from. The graphic uses that team's name, colors and logo.
  - A **color**. Colors that follow a team color say *The team color*; picking a color of your own replaces it, and **Use the team color** puts it back.
  - **Pictures**: **Choose…** (or **Add pictures…** for several, like sponsor logos) picks pictures from your computer. They're copied into Quiver, so moving or deleting the originals later doesn't matter. Click a picture's **×** to remove it.
  
  Boxes that say *From the game* fill in by themselves (with the team names, say). Type something to use your own text instead.
- Under **On air**:
  - **Channel**: which [channel](#channels) it goes to, and which outputs show that channel. If no output shows the channel you pick, it says so.
  - **Layer**: which layer it goes on.
  - **Clears itself after**: a number of seconds after which it takes itself off air. 0 means it stays on until you clear it.
  - **Moved**: moves the whole graphic across (right) and down by that many pixels. Negative numbers move it left and up. The picture is 1920 pixels across and 1080 down.
  - **Size**: makes it smaller or bigger, in percent.

**Change template** picks a different template while keeping what you've typed in the boxes the two templates share. **Edit design** opens the template in the [designer](06-designing-graphics.md).

## Changing a graphic

Click **✎** on its row or button (or cue it and press **E**). Change what you like, then:

- **Save**, or **Save and take** to save it and put it on air.
- If the graphic is on air, the button says **Save (changes it on air)**: the graphic on air changes in place, straight away, without animating off and on again. Handy for fixing a typo on air.
- **Remove** deletes the graphic from the show (it asks first). The scorebug can't be removed.

**⌘Return** (**Ctrl+Enter** on Windows) saves from any box, and **Esc** closes the editor without saving.

## Graphics from a roster

Once a team has a [roster linked](02-game-day.md#rosters-from-a-spreadsheet) on the Game tab, three templates can take its players from the spreadsheet, so you don't type them:

- **Player** (a lower third) and **Player spotlight** (a full screen): in the editor, the **Player** menu lists both teams' players. Pick one, and the team, number, name, details and stat fill in from that player's row. Those boxes turn dim, with a dashed outline, because the spreadsheet decides what they say. **Type it in** goes back to typing.
- **Starting lineup**: in the editor, the **Players** menu has each team's *starters, from the roster*, which are the players with an **x** in the Starter column, in the spreadsheet's order (up to 12).

![A Player lower third with its player picked from the roster](images/rosters-editor.png)

On the rundown, a Player graphic picked from a roster has a menu of that team's players on its row. Pick a player, and the graphic changes to them and is cued, so **Enter** or **Space** puts them on air. One Player lower third for each team covers the whole roster: pick, take, and pick the next.

Linked graphics follow the spreadsheet. Save it with a new stat, a fixed name or different starters, and they change within a second, on the rundown and on air. A player who's taken off the roster keeps what the graphic last said, and so do graphics whose team has no roster linked; the editor says so.

## Take IDs and the keyboard

Every graphic has a **Take ID**: a number up to five digits, shown in yellow on its row or button. Type a Take ID on the keyboard and press **Enter** to cue that graphic, however long the rundown is. Operators call this **Fast Recall**. It's how a show runs fast: print a sheet with your Take IDs (101 for the starting-lineup graphics, 201 for coaches…), and you never have to hunt through the list.

The Take ID box in the show bar shows the number as you type it. If no graphic has that number, it says so. A number you started typing and forgot about is dropped after a few seconds, so a later **Enter** doesn't recall something by accident.

The whole show runs from the keyboard (a number pad is handy). These work on the Show tab whenever you're not typing in a box:

| Key | What it does |
| --- | --- |
| **0–9**, then **Enter** | Cue the graphic with that Take ID |
| **Enter** | Take the cued graphic, and stay on it |
| **+** or **Space** | Take the cued graphic and move down the rundown |
| **−** | Take the cued graphic off air |
| **Shift −** | Take everything off air (on every channel) |
| **↑** **↓** | Move the cue up and down the rundown |
| **Home** **End** | Cue the first or last graphic in the rundown |
| **E** | Edit the cued graphic |
| **Backspace** **Esc** | Fix or forget the Take ID you're typing |
| **?** | Show or hide this list (the **⌨ Keys** button does too) |

So a typical sequence is: type **2**, **0**, **1**, **Enter** (cues Take ID 201), **Enter** (takes it), and later **−** (takes it off).

![The keyboard list](images/show-keys.png)

Clicking a button with the mouse doesn't keep the keyboard: **Enter** and **Space** always go to the show, never to the last button you clicked.

## Good habits

- **Build the rundown before the game**, in the order you expect to use it. Cue the first graphic, and Take walks you down the list.
- **Give related graphics related Take IDs**: 100s for full screens, 200s for people, 300s for sponsors. Write them on a sheet next to the keyboard.
- **Watch Preview before you take**: it shows exactly what's about to go on air, with the live score.
- **Use the buttons** for things that come and go at any time: the scorebug, sponsor bugs, a LIVE bug, the ticker.
- **Set a lower third to clear itself** (say, after 8 seconds) so you can't forget it on air.
- If a graphic looks wrong on air, fix it with **✎**: saving changes it on air in place.

Graphics stay on air when you quit; they're back on air when the app opens again.

Next: [Outputs](04-outputs.md).
