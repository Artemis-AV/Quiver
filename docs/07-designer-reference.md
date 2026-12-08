# Designer reference

Everything in the **Design** tab, one part at a time. New to the designer? Start with the course in [Designing graphics](06-designing-graphics.md).

Keyboard shortcuts show the Mac keys first and the Windows keys after a slash, like **⌘S** / **Ctrl+S**. **Option** on a Mac is **Alt** on Windows.

![The designer](images/design-tour.png)

## The top bar

| Control | What it does |
| --- | --- |
| Scene name | The open scene's name, with *Not saved yet* (a new scene) or *Changed, not saved*. |
| **↶** **↷** | Undo and redo (**⌘Z** / **Ctrl+Z**, **⇧⌘Z** / **Ctrl+Shift+Z**). Typing in one box, or one drag, is one step. |
| **+ Add** | Adds an object: Text, Rectangle, Shape, Image, Group, Ticker, Rotator or Clock. It goes into the selected group, or just in front of the selected object, or on top. |
| **All parts** | Shows the parts that only appear sometimes (like the caption), with sample numbers where the game has none. Untick it to see the scene as it would be on air right now. |
| **Safe areas** | Shows the title-safe area (5% in) and action-safe area (3.5% in). |
| Background | What's behind the frame on the canvas: **Checkerboard** (see-through), **Black**, **Green** or **White**. Only for the canvas; it doesn't change the scene. |
| Zoom | **Fit** (the whole frame), or 25% to 200%. **⌘** / **Ctrl** and scroll zooms too. |
| **Import…** | Brings in a scene someone exported. |
| **Export…** | Saves the open scene, and the pictures it uses, to one file to share (save it first). |
| **?** | The keyboard shortcuts. |
| **Revert** | Puts the scene back to how it was last saved. |
| **Save** | Saves the scene (**⌘S** / **Ctrl+S**). Graphics on air made from it change straight away. |

## Scenes

The list on the left has every scene, by type: scorebugs, lower thirds, full screens, tickers, corner bugs and other. Click one to open it (if the open scene has changes you haven't saved, it asks first).

The two menus above the list narrow it, like the Show tab's template picker: the first to one type (all the lower thirds, grouped by style), the second to one style (all the Glass scenes, grouped by type). **Custom** lists the scenes you made.

- **New**: a new, empty scene. It's listed under *Not saved yet* until you save it.
- **Duplicate**: a copy of the open scene (with any unsaved changes), to change without touching the original.
- *Changed*: a scene that came with the app, which you've changed and saved.
- *Custom*: a scene you made (or imported).

To delete one of your own scenes, open it, select nothing, and click **Delete this scene** at the bottom of the scene's settings. For a changed built-in scene, the button is **Go back to the original** instead. Built-in scenes themselves can't be deleted.

Scenes are kept in the `templates` folder of the settings folder (**Settings → This Mac → Show settings folder**, or **This PC** on Windows).

## Objects

The **Objects** list shows the open scene's objects, *front first*: the top of the list is drawn in front of everything below it.

- Click to select; **Shift**-click to add to or take from the selection.
- Double-click to name an object (or type in the name box at the top of the inspector). Names are only for you.
- **▾** opens and closes a group.
- **◐** marks an object with a **Shown** condition (it only shows sometimes).
- The dot on the right turns an object off: it's not drawn, on the canvas or on air, until you turn it back on.
- The lock stops an object being clicked or dragged on the canvas, so you can work on what's behind it. You can still select it in the list.

## The canvas

The canvas is the 1920 × 1080 frame, drawn by the same engine that draws the outputs, so what you see is what goes on air (with your live game data).

- **Click** an object to select it. Clicking selects the object itself, even inside a group; **Option**-click / **Alt**-click selects the group around it.
- **Shift**-click adds to or takes from the selection.
- **Drag on an empty spot** to draw a box: everything entirely inside it is selected.
- **Drag** a selected object to move it.
  - Things snap to the frame's edges and middle, the safe areas, and other objects' edges and middles. A blue line shows what it snapped to. Hold **⌘** / **Ctrl** while dragging to turn snapping off.
  - Hold **Shift** to move straight across or straight down.
  - Hold **Option** / **Alt** as you start dragging to leave a copy behind.
- **Drag a handle** (the white squares) to resize. Hold **Shift** on a corner handle to keep the shape.
- **Arrow keys** nudge by 1 pixel; with **Shift**, by 10.
- **Double-click** a text object to jump to its text box in the inspector.

## The inspector

The right side shows the settings of what's selected. Every number box can be typed in; empty boxes use the default shown in gray.

At the top: the object's kind and name, and buttons to bring it forward (**↑**, **⌘]** / **Ctrl+]**), send it back (**↓**, **⌘[** / **Ctrl+[**), duplicate it (**⧉**, **⌘D** / **Ctrl+D**), ungroup it (**⊟**, groups only) and delete it (**×**).

### Position (every object)

| Setting | What it does |
| --- | --- |
| **Across, down** | Where its top-left corner is, in pixels from the frame's left and top (inside a group: from the group's corner). |
| **Width, height** | Its size. Text and groups can leave these empty (*auto*). |
| **Turn** | Rotates it, in degrees. |
| **Opacity** | How solid it is: 100% is solid, 0% invisible. |
| **Line up** | Lines it up with the frame: left, center across, right, top, middle, bottom. With several objects selected, lines them up with each other; with three or more, **⋯** and **⋮** space them evenly. |
| **Shown** | When it shows: **Always**, or only when something is true (see [Conditions](#conditions)). |
| **Hide what's outside the group** | (Groups.) Anything sticking out of the group's box isn't drawn. Useful for things that slide in from behind an edge. |

### Text

| Setting | What it does |
| --- | --- |
| **Text** | What it says. Text in `{ }` is filled in on air: a field like `{name}`, or game data like `{game.home.score}`. |
| **Insert…** | Puts a field or game data at the cursor: your published fields, the scene's team fields, and *The game* (see [Game data](#game-data)). |
| **Publish as a field…** | Makes the text a blank the operator fills in on the Show tab (see [Published fields](#published-fields)). Once published, **Unpublish** makes it fixed text again. |
| **Font** | Roboto, Barlow Condensed, Montserrat, Saira Condensed and Antonio come with the app, so they look the same everywhere. Any font installed on the computer works too; type its name (the list suggests them). On a Mac, install fonts with Font Book. On Windows, right-click the font file and choose **Install**, then restart Quiver. Under it, the weight, from Regular to Black (each font has some of them: Roboto from Bold to Black, the others from Semibold to Extra bold, and Antonio up to Bold). |
| **Size** | The text's size in pixels, and **spacing** between letters (0.05 is a little wider, −0.02 a little tighter). |
| **Color** | See [Colors](#colors). |
| **Align** | Left, center or right; and top, middle or bottom in its box. |
| **Letters** | **As typed**, **UPPERCASE** or **lowercase**; **Italic**; **Even digits** (every digit the same width, so a running clock or a changing score doesn't wiggle). |
| **Too long?** | What happens when the text is wider than its box: **Squeeze** (letters narrowed to fit, the default), **Shrink** (smaller text) or **Let it run over**. **pad** keeps that many pixels clear at each end. |
| **Lines** | **Several lines** lets the text wrap onto more lines (it no longer squeezes); the number is the line spacing (1 is normal). |
| **Text shadow** | A soft shadow under the letters: how far **down**, how much **blur**, and its color. |
| **On change** | An animation when the text changes on air (a score going up): **Pop**, **Flip** or **Fade**. **Only going up** skips it when a number goes down (a correction). **Shine** sweeps a highlight across it. |

### Picture (Image)

| Setting | What it does |
| --- | --- |
| **Picture** | **A picture** (then **Choose…**: PNG, JPEG, GIF, WebP or SVG, copied into the app), **Home logo**, **Away logo**, a team field's logo, or a published picture field. |
| **Publish as a field…** | Lets the operator choose the picture for each graphic. |
| **Fit** | **Whole picture** (all of it, with space around if the shapes differ), **Fill the box** (cropped to fill it) or **Stretch**. |

Images also have **Animation**, but no **Look** (fill, corners, border).

### Shape

**Shape**: circle, oval, triangle (up, down, left or right), diamond, chevron, slanted bar, football, or rectangle. Its color is its **Fill**, under **Look**.

### Clock

| Setting | What it does |
| --- | --- |
| **Shows** | **Count down minutes** (from when the graphic goes on air), **Count down to a time** (like 7:00 PM today), **Count up** (from when it goes on air), or **Time of day**. **Publish as a field…** lets the operator choose. |
| **Minutes** | (Count down minutes.) How long: 5 counts down 5:00, 4:59… |
| **Until** | (Count down to a time.) The time: `7:00 PM`, `7pm` or `19:00`. Without AM or PM, the next one. |
| **At zero** | What it shows when the countdown is over, like *Starting now* (0:00 if empty). |
| **Format** | (Time of day.) 7:42, 7:42 PM, 19:42 or 7:42:05. |

The rest are the same as text. Clocks count from when the graphic went on air, even if an output restarts.

### Ticker

| Setting | What it does |
| --- | --- |
| **Items** | One item per line, or a field (publish it so the operator types them). |
| **Speed** | How fast it crawls, in pixels a second (140 by default). |
| **Between** | What goes between items (like •), and the gap in pixels. |
| **Font**, **Size**, **Color** | As for text. |

### Rotator

| Setting | What it does |
| --- | --- |
| **Shows** | **Pictures** (like sponsor logos) or **Text** (lines of text). |
| **Items** | One per line (pictures are file names), or a field. Publish it to let the operator choose the pictures or type the lines. |
| **Captions** | (Text.) A small line over each item, one per line in the same order: *Instagram* over *@hornetsathletics*. |
| **Each for** | How many seconds each item stays. |
| **Change** | How one item changes to the next (any animation, see [Animation](#animation)). |

### Look

Rectangles, shapes, text, groups, tickers and clocks have a **Look**:

| Setting | What it does |
| --- | --- |
| **Fill** | **None**, **Color** or **Gradient**. A gradient has an **Angle** (180 is top to bottom, 90 left to right) and colors at points from 0% to 100%; **+ Color** adds one. |
| **Corners** | Rounds the corners, in pixels. |
| **Border** | A line around it: its width in pixels, and its color. |
| **Shadow** | A shadow behind it: how far **down**, how much **blur**, and its color. |

### Animation

| Setting | What it does |
| --- | --- |
| **On** | How it arrives when the graphic goes on air, how long it takes (ms), and how long it waits first (**after**, ms). |
| **Off** | How it leaves. **With the scene** means it does nothing of its own and leaves with the whole scene. |
| **While on** | **Stays still**, **Pulses** (fades in and out), **Breathes** (grows and shrinks a little) or **Spins**, for as long as it's on air. |

The animations:

| Name | What you see |
| --- | --- |
| **Fade** | Fades in (or out). |
| **Wipe from left**, **right**, **top**, **bottom** | Revealed from that edge, like a curtain. |
| **Wipe from center** | Revealed from the middle outwards, across. |
| **Wipe from middle** | Revealed from the middle outwards, up and down. |
| **Slide in from left**, **right**, **top**, **bottom** | Slides in a little way from that side as it fades in. |
| **Push from left**, **right**, **top**, **bottom** | Moves in its whole width (or height) from that side. Put it in a group with **Hide what's outside the group** to have it appear from behind an edge. |
| **Grow across**, **Grow up** | Stretches from nothing to full width (or height). |
| **Zoom** | Grows in from a little smaller, fading in. |
| **Pop** | Springs in from small, with a bounce. |
| **Flip** | Flips down into place. |
| **Blur** | Comes into focus. |

An object's **Off** plays the animation backwards (a wipe from left leaves towards the left).

### Several objects

With several objects selected: **Line up** (with each other, and even spacing for three or more), **Group** (**⌘G** / **Ctrl+G**), **Duplicate** and **Delete**.

### The scene (nothing selected)

Click an empty spot of the canvas or press **Esc** to select nothing. The inspector then shows the scene's own settings:

| Setting | What it does |
| --- | --- |
| **Name** | What the scene is called, in the designer and on the Show tab. |
| **Kind** | Where it's listed: scorebugs, lower thirds, full screens, tickers, corner bugs or other. Scorebugs can be picked as the scorebug's **Look** on the Game tab. |
| **Goes on** | The layer its graphics go on (each graphic can still be moved to another layer on the Show tab). |
| **About** | A line describing it, shown on the Show tab's template picker. |
| **Grows from** | The point the scene grows and shrinks from when a graphic's **Size** is changed on the Show tab (or the scorebug's size, on the Game tab). **Middle of the objects** puts it in the middle of what's drawn. |
| **Scene animation** | The whole scene's **On** and **Off**, on top of each object's own. **Off** is *The in, backwards* unless you pick one. |
| **Published fields** | The scene's fields (below). |

## Published fields

A **field** is a blank the operator fills in for each graphic, on the Show tab. **Publish as a field…** (on text, pictures, a clock's mode, ticker and rotator items) makes one from what's there, or **+ Field** (in the scene's settings) adds one you can then use in text, like `{sponsor}`.

Each field has:

- A **label**: what the operator sees (*Name*, *Title*).
- A **type**, which decides what the Show tab shows for it:

  | Type | On the Show tab |
  | --- | --- |
  | **Text** | A line of text. |
  | **Long text** | A bigger box, for several lines (ticker items, a lineup). |
  | **Number** | A number. |
  | **On or off** | A switch. Use it in **Shown** to show a part only when it's on. |
  | **Choice** | A menu of choices (type them, with commas between). |
  | **Team** | The two teams to pick from. Then `{team.name}`, `{team.color}`, `{team.logo}` and `{team.score}` (for a field called *team*) use that team. |
  | **Color** | A color picker. |
  | **Picture** | **Choose…** a picture. |
  | **Pictures** | **Add pictures…**: several pictures, like sponsor logos for a rotator. |

- Its `{name}`, to use in text.
- Its **sample**: what new graphics start with, and what the designer shows. A sample can use game data, like `{game.home.name} vs {game.away.name}`: the Show tab then says *From the game* until the operator types something else.

**↑** moves a field up the list (the Show tab shows them in this order), and **×** removes it.

## Colors

Every color setting has the same control: a color square, the opacity (100% solid, 0% clear) and a menu with these choices.

| Choice | The color |
| --- | --- |
| **Fixed color** | The color you pick with the square. |
| **Home color**, **Away color** | The team's color from the Game tab. A slider appears to make it darker or lighter. |
| (a team field's) **color** | The color of the team the operator picked. |
| **Field: …** | A published color field. |
| **Readable on home color** (or away) | White or near-black, whichever reads better on that team's color. Use it for text on a team-colored background. |
| **Expression…** | Anything you can write as data (see below), like `{game.home.color\|mix:#000:0.5}` (the home color, half darker). |

## Game data

These fill in by themselves when written in `{ }` in text, colors, pictures or conditions. The **Insert…** menu has the common ones.

| Data | What it is |
| --- | --- |
| `{game.home.name}`, `{game.away.name}` | Team names. |
| `{game.home.score}`, `{game.away.score}` | Scores (runs in baseball). |
| `{game.home.color}`, `{game.away.color}` | Team colors (for colors). |
| `{game.home.logo}`, `{game.away.logo}` | Team logos (for pictures); empty when a team has none. |
| `{game.home.fouls}`, `{game.home.bonus}` | Basketball: team fouls, and whether the team is in the bonus. |
| `{game.home.timeouts}` | Football: timeouts left. |
| `{game.home.possession}` | Football: has the ball. Baseball: is batting. |
| `{game.status}` | Where the game is, for a status line: *2nd · 4:32*, *End of 2nd* when the clock reaches zero, *Top 5th* in baseball. |
| `{game.period}` | The period or quarter: 1st, 2nd, 3rd, 4th, OT… |
| `{game.clock}` | The game clock: 6:24, or 59.8 under a minute. |
| `{game.shotClock}` | The shot clock (basketball) or play clock (football); empty when it's off. |
| `{game.playClock}` | Football: the play clock (the same as `game.shotClock`). |
| `{game.caption}`, `{game.showCaption}` | The caption, and whether it's on (and not empty). |
| `{game.showFouls}` | Whether the fouls are on (Game tab). |
| `{game.sport}` | basketball, football, baseball or softball. |
| `{game.down}`, `{game.toGo}`, `{game.downDistance}` | Football: the down (3rd), the yards to go (7, Goal), and both (3rd & 7). |
| `{game.ballOn}`, `{game.flag}` | Football: the yard line, and whether a flag is down. |
| `{game.inning}`, `{game.top}`, `{game.half}` | Baseball: the inning (7th), whether it's the top, and *top* or *bottom*. |
| `{game.balls}`, `{game.strikes}`, `{game.outs}`, `{game.count}` | Baseball: the count (and both as 2-1) and outs. |
| `{game.bases.first}`, `.second`, `.third` | Baseball: a runner on that base. |

A scene's own fields are written with their name: `{name}`, `{title}`. A **Team** field called *team* gives `{team.name}`, `{team.score}`, `{team.color}`, `{team.logo}` and the rest, for whichever team the operator picked.

### Filters

A filter changes a value: write it after a `|`. Filters can be chained: `{game.home.name|trim|upper}`.

| Filter | What it does | Example |
| --- | --- | --- |
| `upper`, `lower`, `trim` | Capitals, small letters, no spaces around it. | `{name\|upper}` |
| `default:text` | The text when the value is empty. | `{title\|default:Coach}` |
| `if:yes:no` | *yes* when the value is true, *no* when it isn't. | `{game.top\|if:▲:▼}` |
| `not` | True when it's false, and the other way round. | `{game.home.logo\|not}` |
| `eq:x`, `ne:x` | True when it is (or isn't) *x*. | `{game.period\|eq:OT}` |
| `gt:n`, `lt:n`, `lte:n` | True when it's more than, less than, or no more than *n*. | `{game.outs\|gt:1}` |
| `add:n`, `mul:n` | Adds, or multiplies by, a number. | `{game.home.fouls\|add:1}` |
| `min:n`, `max:n` | No more than *n*, no less than *n*. | `{logos\|count\|min:6}` |
| `pad:n` | Pads with zeros to *n* digits. | `{number\|pad:2}` → 07 |
| `ordinal` | 1 → 1st, 2 → 2nd. | `{round\|ordinal}` |
| `initial` | The first letter, as a capital. | `{game.home.name\|initial}` → H |
| `mix:color:amount` | Mixes a color with another: `mix:#000:0.7` is 70% of it with 30% black. | `{game.home.color\|mix:#fff:0.8}` |
| `ink` | White or near-black, whichever reads better on the color. | `{game.away.color\|ink}` |
| `alpha:n` | The color, see-through (0 to 1). | `{game.home.color\|alpha:0.5}` |
| `first`, `count` | The first item of a list, and how many there are (lines, or items with `\|` between). | `{logos\|count}` |
| `nth:i` | Item *i* of a list (0 is the first). | `{players\|nth:2}` |
| `line:i` | Line *i* of a long text (0 is the first). | `{points\|line:0}` |
| `part:i` | Part *i* of a line with commas (0 is the first). | `{players\|line:0\|part:1}` → the first player's name |
| `col:i` | Part *i* of every line, as a list. | `{accounts\|col:1}` |
| `join` | A list on one line, with commas between (`join:/` puts another mark between). | `{players\|col:1\|join}` |

The built-in **Starting lineup** and **Team stats** full screens show what these can do: one *Long text* field with a line per player (`23, Jordan Smith, Guard`), and text objects that pick out a line and a part of it.

## Conditions

**Shown → When…** shows an object only when a value is *true*. A value is false when it's empty, `0`, `false`, `no` or `off`, and true otherwise. So:

- `{title}`: when the title field has something in it.
- `{game.home.logo|not}`: when the home team has no logo.
- `{game.period|eq:OT}`: in overtime.
- `{game.outs|gt:1}`: with two outs.
- `{game.sport|eq:football}`: only in football.
- `{show_sponsor}`: an **On or off** field, so the operator can turn a part on and off for each graphic.

## Keyboard shortcuts

These work on the Design tab when you're not typing in a box (**?** in the top bar shows them too):

| On a Mac | On Windows | What they do |
| --- | --- | --- |
| Click, **Shift**-click | Click, **Shift**-click | Select, add to the selection |
| **Option**-click | **Alt**-click | Select a group |
| Drag | Drag | Move. **Shift** keeps it straight, **⌘** / **Ctrl** turns snapping off, and **Option** / **Alt** leaves a copy |
| **Arrows** | **Arrows** | Nudge 1 pixel (10 with **Shift**) |
| **⌘Z**, **⇧⌘Z** | **Ctrl+Z**, **Ctrl+Shift+Z** | Undo, redo |
| **⌘C**, **⌘X**, **⌘V**, **⌘D** | **Ctrl+C**, **Ctrl+X**, **Ctrl+V**, **Ctrl+D** | Copy, cut, paste, duplicate |
| **⌘A** | **Ctrl+A** | Select everything |
| **⌘G**, **⇧⌘G** | **Ctrl+G**, **Ctrl+Shift+G** | Group, ungroup |
| **⌘]**, **⌘[** | **Ctrl+]**, **Ctrl+[** | Bring forward, send back (to the front or the back with **Shift**) |
| **Delete** | **Delete** | Delete |
| **Tab**, **Esc** | **Tab**, **Esc** | Next object; up to the group, then nothing |
| **⌘0**, **⌘1**, **⌘+**, **⌘−** | **Ctrl+0**, **Ctrl+1**, **Ctrl++**, **Ctrl+−** | Fit, 100%, zoom in, zoom out (or **⌘** / **Ctrl** and scroll) |
| **⌘S** | **Ctrl+S** | Save |

## The scene director

The bar at the bottom shows every animation in time. **▾** folds it away.

- **▶ On** plays the scene going on air; **▶ Off** plays it coming off. A yellow line follows along.
- Each row is an object (with **Whole scene** at the top). Blue bars are **on** animations, on the left; red bars are **off** animations, on the right; **ON AIR** in the middle is the time the graphic spends on air.
- Drag a bar to change when it starts; drag its left or right end to change how long it takes. Times snap to 50 ms (hold **Option** / **Alt** for 10 ms).
- Double-click an empty spot in a row to add a fade there.
- Drag along the ruler to scrub: the canvas shows that moment, frozen. Click the canvas or press **Esc** to go back.
- A faded red bar on the **Whole scene** row is *the in, backwards*: the scene's off animation when you haven't chosen one.

Next: [Built-in templates](08-templates.md).
