# Designing graphics

The **Design** tab is where graphics are made. Every graphic that comes with Quiver was made with it, and you can change any of them or make your own from scratch: lower thirds in your school's colors, a sponsor's own full screen, a scorebug in a different style.

This page is a course. It starts with the ideas everything is built on, then walks you through making a real lower third, step by step, from an empty screen to taking it on air. It takes about half an hour. You don't need to have designed anything before. Every button and setting is also described in the [designer reference](07-designer-reference.md).

## The ideas behind it

### A scene is a design; a graphic is a scene filled in

A **scene** (the Show tab calls it a *template*) is a design: a bar here, a name there, these colors, this animation. On the Show tab, you make **graphics** from scenes and fill in their blanks: the "Name and title" scene becomes "Dana Price, Head Coach" and "Chris Lane, Assistant Coach". Change the scene, and every graphic made from it changes too.

### The frame is 1920 by 1080

Everything is drawn on a frame 1920 dots (pixels) across and 1080 down: the size of an HD picture. Every position is two numbers:

- **Across**: how far from the left edge, from 0 to 1920.
- **Down**: how far from the top, from 0 to 1080.

So 0, 0 is the top-left corner, 960, 540 is the middle, and 1920, 1080 is the bottom-right corner. A lower third usually sits around 150 across and 714 to 860 down, above the scorebug, which sits from 920 down.

![The frame: across and down, the title-safe area, and where graphics usually go](images/frame.png)

Keep text inside the **title-safe area** (5% in from each edge): some TVs and video players crop the edges of the picture. The designer can show it (tick **Safe areas**).

### See-through is the checkerboard

Wherever there's nothing drawn, the graphic is see-through and the video shows. The designer shows see-through parts as a dark checkerboard. When your graphic is on air, the checkerboard is your camera picture.

### Objects

A scene is made of **objects**:

- **Text**: a line (or lines) of text.
- **Rectangle**: a box, in a color or a gradient, with rounded corners, a border and a shadow if you like.
- **Shape**: a circle, an oval, a triangle, a diamond, a chevron, a slanted bar or a football.
- **Image**: a picture, like a team logo, a sponsor's logo or a photo.
- **Group**: objects kept together, to move, animate and hide as one.
- **Ticker**: text crawling along a line.
- **Rotator**: pictures (or lines of text) shown one after another.
- **Clock**: a countdown, a clock that counts up, or the time of day.

Each object has a position and a size. Objects stack: ones higher in the **Objects** list are drawn in front of ones lower down. That's why the list says *front first*.

### Fields and game data

Text (and pictures, and colors) can come from three places:

1. **Typed into the scene**: the same on every graphic made from it, like the word "HALFTIME" on a halftime card.
2. **A field**: a blank the operator fills in for each graphic on the Show tab, like a name. You make one by *publishing* the object's text.
3. **Game data**: filled in by the app from the Game tab, like the home team's name or the score. You add it from the **Insert…** menu, and it looks like `{game.home.score}` in the text box. On air, it's replaced with the real thing, and it changes by itself when the score changes.

### Animation

Each object can animate **on** (as the graphic goes on air) and **off** (as it's taken off), and the whole scene can too. The **scene director** at the bottom shows every animation in time, like a video editor's timeline.

## A tour of the designer

![The designer with the Name and title scene open](images/design-tour.png)

- **Top bar**: the scene's name (and *Not saved yet* or *Changed, not saved*), then **↶** and **↷** (undo and redo), **+ Add** (add an object), **All parts**, **Safe areas**, the background behind the canvas (**Checkerboard**, black, green or white), the zoom (**Fit**, or 25% to 200%), **Import…** and **Export…** (share scenes), **?** (keyboard shortcuts), **Revert** and **Save**.
- **Left, Scenes**: every scene, by type. Click one to open it. The two menus above the list show only one type or one style (like Glass). **New** starts an empty scene, and **Duplicate** makes a copy of the open one. Scenes you've changed say *Changed*, and ones you made say *Custom*.
- **Left, Objects**: the objects in the open scene, front first. Click one to select it. Its dot turns it off (it's not shown on air either, until you turn it back on), and its lock stops it being clicked on the canvas, so you can work on what's behind it.
- **Middle, the canvas**: the frame, with the scene drawn exactly as it goes on air. Click to select, drag to move, drag the white squares (handles) to resize.
- **Right, the inspector**: the settings of whatever is selected. With nothing selected, it shows the scene's own settings.
- **Bottom, the scene director**: the animations in time.

## Course: a coach's lower third

You're going to make this: a bar in the home team's color with a gold stripe on the left, the coach's name in big capitals, and their title under it. The bar wipes on from the left, the name slides in, and the title fades in. The operator fills in the name and title for each coach.

### Step 1: Start a new scene

1. Click the **Design** tab.
2. Above the list of scenes, click **New**.

A new, empty scene called *New graphic* appears at the top of the list, under *Not saved yet*. Nothing is selected, so the inspector on the right shows the scene's settings:

3. In **Name**, type `Coach`. This is what it's called in the list of scenes, and on the Show tab.
4. **Kind** already says **Lower thirds**, and **Goes on** says **Lower third**: the layer its graphics go on. That's what we want.

![A new scene called Coach](images/course-1-new.png)

### Step 2: The bar

1. Click **+ Add** in the top bar, and choose **Rectangle**. A rectangle appears in the middle of the frame, selected: it has a blue outline and white squares (handles) around it.
2. At the top of the inspector, click the box that says *Rectangle* and type `bar`. Naming objects makes them easy to find in the Objects list later.
3. Under **Position**, set **Across, down** to `150` and `760`, and **Width, height** to `800` and `100`. The rectangle moves to the lower third.

   (You could drag it there instead, and drag its handles to size it. Typing numbers is exact, which matters when you want things to line up.)

4. Under **Look**, **Fill** already says **Color**. Next to the color square is a menu that says **Fixed color**: choose **Home color**. The bar turns the home team's color, and if you change the home team's color on the Game tab, the bar changes too.

### Step 3: The stripe

1. **+ Add → Rectangle** again, and name it `stripe`.
2. Set **Across, down** to `150`, `760`, and **Width, height** to `12`, `100`. It sits over the left end of the bar (it's above the bar in the Objects list, so it's in front).
3. Under **Look**, click the color square and pick a gold or yellow.

Tip: to see your work bigger, change the zoom in the top bar from **Fit** to **75%**, and scroll the canvas to the lower third. **⌘0** (**Ctrl+0** on Windows) goes back to Fit.

![The bar and the stripe](images/course-2-bar.png)

### Step 4: The name

1. **+ Add → Text**, and name it `name`.
2. Set **Across, down** to `182`, `768`, and **Width, height** to `740`, `56`. That's 20 pixels in from the stripe, near the top of the bar.
3. Under **Text**, select the word *Text* in the box and type `Dana Price`. This is sample text; the operator will type the real name.
4. **Size**: `44`. (The font is Roboto, and the weight under it is already **Extra bold**.)
5. **Color**: in the menu next to the color square, choose **Readable on home color**. The text is white on a dark team color and near-black on a light one, so it can always be read.
6. **Align**: **Left**.
7. **Letters**: **UPPERCASE**. You can still type the name normally; it's shown in capitals.

### Step 5: The title

1. **+ Add → Text**, and name it `title`.
2. **Across, down** `182`, `820`; **Width, height** `740`, `32`.
3. Text: `Head Coach`. **Size** `26`. In the weight menu under the font, choose **Regular** (thinner than the name).
4. **Color**: **Readable on home color**. **Align**: **Left**.

![The name and title on the bar](images/course-3-text.png)

### Step 6: Let the operator fill in the name and title

Right now, every graphic made from this scene would say *Dana Price, Head Coach*. To make the name a blank to fill in, you **publish** it:

1. Click **name** in the Objects list.
2. Under the text box, click the **Publish as a field…** button.
3. It asks what the operator should see this field as. Type `Name` and click **Publish**.

The text box now says `{name}`: the field. The canvas still shows *Dana Price*, which is now the field's **sample** (what new graphics start with).

4. Do the same for **title**, and call it `Title`.

Click an empty spot of the canvas (or press **Esc**) to select nothing. At the bottom of the scene's settings, **Published fields** lists *Name* and *Title*, with their samples. You can rename them, reorder them with **↑**, change their samples, or add one with **+ Field**.

![The published fields](images/course-4-fields.png)

### Step 7: Animate it

Select each object and set its **On** animation, under **Animation** at the bottom of the inspector. The two numbers next to the animation are how long it takes, and how long it waits before it starts, in milliseconds (1000 milliseconds is one second).

| Object | On | Takes | After |
| --- | --- | --- | --- |
| **bar** | Wipe from left | 500 | 0 |
| **stripe** | Wipe from top | 300 | 100 |
| **name** | Slide in from left | 400 | 200 |
| **title** | Fade | 300 | 400 |

Then select nothing (click an empty spot of the canvas), and under **Scene animation** set **Off** to **Fade**, `300`. That's how the whole graphic leaves: it fades out.

![The name's animation](images/course-5-animation.png)

Now watch it: in the **scene director** at the bottom, click **▶ On**. The canvas plays the graphic coming on air, and a yellow line (the playhead) shows where it is in time. **▶ Off** plays it leaving.

![The scene director while the scene plays on](images/course-5-director.png)

Each blue bar is an object's **on** animation; the red bars on the right are the **off** animations. You can change the timing right here:

- Drag a bar left or right to change when it starts.
- Drag a bar's left or right end to change how long it takes.
- Double-click an empty spot in a row to add a fade there.
- Drag along the ruler (the numbers at the top) to scrub: the canvas shows that moment of the animation, frozen.

### Step 8: Save

Click **Save** at the top right (or press **⌘S**, or **Ctrl+S** on Windows). *Coach* moves to **Lower thirds** in the list of scenes, with a *Custom* tag.

### Step 9: Put it on air

1. Click the **Show** tab, and **+ Add** next to the rundown.
2. Under **Lower thirds**, click **Coach**.
3. The editor has your two fields, **Name** and **Title**. Type `Chris Lane` and `Assistant Coach`.

   ![A graphic made from the Coach scene](images/course-6-show.png)

4. Click **Add and take**. Your graphic animates on air.

That's the whole process. Everything else in the designer builds on these steps.

## Showing the score and other game data

Text can show the game as it happens. Here's a banner across the top of the picture with the teams and the score:

1. On the **Design** tab, click **New**, and name the scene `Score banner`. Set **Kind** to **Other** and **Goes on** to **Second bug** (so it can be on air with a lower third).
2. **+ Add → Rectangle**. **Across, down** `560`, `60`; **Width, height** `800`, `72`. Under **Look**, pick white.
3. **+ Add → Text**, with the same position and size. Set its **Color** to a near-black.
4. Click in the text box and delete *Text*. Then use the **Insert…** menu under the box: choose **The game → Home name**. It adds `{game.home.name}` where the cursor is.
5. Type a space, then **Insert… → Home score**. Type ` · ` (a space, a dot, a space), then insert **Away name**, a space, and **Away score**.
6. **Size** `36`, **Letters** **UPPERCASE**.

The canvas shows the real teams and score from the Game tab: *HORNETS 42 · MOUNTAINEERS 38*. On air, the banner changes by itself when the score changes; there's nothing to take again.

![A score banner made from game data](images/course-7-data.png)

The **Insert…** menu has everything the game knows: team names, scores, fouls and timeouts, the period, the clocks, the caption, football's down and distance, baseball's inning and count, and your published fields. The [designer reference](07-designer-reference.md#game-data) lists them all, with the *filters* that change how they look, like `{game.period|upper}`.

Colors and pictures can come from the game too: **Home color** and **Away color** in any color menu, and **Home logo** and **Away logo** for pictures.

## Showing something only some of the time

Every object has a **Shown** menu under **Position**. **Always** is the usual, but an object can also show only when something is true:

- **Title has something** (one for each field): the title line only shows when the graphic has a title. A field left empty shows its sample, so clear the title's sample under **Published fields** first. Try it on the Coach scene: a graphic with no title then shows just the name.
- **The caption is on**, **Team fouls are on**, **Home is in the bonus**, **Home has the ball**, **Baseball: runner on first**, **Home has no logo**, and others from the game.
- **When…**: your own condition (see [Conditions](07-designer-reference.md#conditions)).

The built-in scorebugs use this a lot: the caption, the fouls, the bonus marker and the football each have a **Shown** condition.

While you design, the canvas shows everything, including parts that only show sometimes (with sample numbers when the game has none). Untick **All parts** in the top bar to see the scene exactly as it would be on air right now.

## Pictures and logos

**+ Add → Image** adds a picture. It starts as the home team's logo. Under **Picture**, choose:

- **Home logo** or **Away logo**: the logos from the Game tab.
- **A picture**, then **Choose…** to pick a picture from your computer (a PNG with a see-through background is best for logos). It's copied into Quiver.
- A published picture field, if the scene has one.

**Fit** decides what happens when the picture's shape isn't the box's shape: **Whole picture** (all of it, with space around it), **Fill the box** (cropped to fill it) or **Stretch**.

To let the operator choose the picture for each graphic (a sponsor's logo, a player's photo), click **Publish as a field…** under the picture. The Show tab then has a **Choose…** button for it.

## Changing a built-in graphic

The scenes that come with the app can be changed like your own:

1. Click the scene in the list (say, **Name and title**).
2. Change what you like: select the name and pick another font, change a color, change an animation.
3. **Save**.

The scene now says *Changed* in the list. Every graphic made from it changes, including any that are on air (they change in place). To undo everything, select nothing and click **Go back to the original** at the bottom of the scene's settings.

To keep the original and make a variation of it instead, click **Duplicate** first, and change the copy.

From the Show tab, **Edit design** in a graphic's editor opens its scene in the designer.

## Sharing scenes

**Export…** saves the open scene to a file (`Coach.scene.json`), with every picture it uses inside it. Send it to someone else with Quiver, and they click **Import…** to add it to their app. (Save the scene before exporting it.)

Fonts aren't inside the file: if the scene uses a font that doesn't come with the app (Roboto, Barlow Condensed, Montserrat, Saira Condensed and Antonio do), the other computer needs that font installed too.

## Tips for good broadcast graphics

- **Big and bold.** Viewers watch on phones. Names at 40 pixels or more, and bold weights.
- **Contrast.** Light text on dark, or dark on light. **Readable on home color** does this for team colors.
- **Inside the safe area.** Tick **Safe areas** and keep text inside the inner box.
- **Leave the scorebug alone.** Lower thirds should end above 860 down, so they don't cover the scorebug or its caption.
- **Short animations.** 300 to 600 milliseconds feels lively; over a second feels slow. Stagger objects by 100 to 200 milliseconds so they arrive one after another. Leave faster than you arrive.
- **Plan for long names.** Type the longest name you can think of as the sample. A text's **Too long?** setting squeezes or shrinks long text to fit its box.
- **Name your objects** (bar, name, logo…). The Objects list and the scene director are much easier to read.
- **Undo is your friend.** **⌘Z** undoes and **⇧⌘Z** redoes (**Ctrl+Z** and **Ctrl+Shift+Z** on Windows), and **Revert** goes back to the last save.

Next: the [designer reference](07-designer-reference.md), with every setting and shortcut.
