# The scoreboard reader

The scoreboard reader watches the gym's (or the stadium's) scoreboard through a camera and reads the numbers off it, so the scorebug follows the real board without anyone pressing buttons. It reads the scores, the clock, the period and, depending on the sport, the shot clock, fouls, the down and distance, timeouts, or the inning, count and outs.

![The scoreboard reader with a box around each number](images/reader.png)

## What you need

Something that shows Quiver the scoreboard:

- A **camera** connected to the computer (a webcam, or a camera through a capture card), pointed at the scoreboard. On Windows, USB cameras and capture cards work, and so do Blackmagic Design cards with their *Desktop Video* driver.
  - **On a Mac**, the first time you pick a camera, macOS asks whether Quiver may use it. Click **Allow**. If you clicked **Don't Allow**, turn Quiver on in **System Settings → Privacy & Security → Camera**.
  - **On Windows**, if no cameras show up, open **Settings → Privacy & security → Camera** and turn on **Camera access** and **Let desktop apps access your camera**.
- An **NDI** source: a camera on your network, or a camera input from vMix.
- A **video file** of the scoreboard (a .mov or .mp4, or on Windows also .m4v, .wmv, .avi or .mkv). It's handy for setting up the boxes before the game, from a recording of last week's game.
- **ScoreSight** or another program that already reads the board and publishes the numbers (see [ScoreSight or a data feed](#scoresight-or-a-data-feed)).

The camera doesn't need to be good, but the numbers should be sharp and fill a reasonable part of the picture. Zoom in on the board, keep the camera still (a tripod or a clamp), and avoid glare across the digits.

## Setting it up

1. Click the **Scoreboard reader** tab.
2. Under **From**, pick where the video comes from: **Camera or capture card**, **NDI** or **Video file**, then pick the camera, the NDI source (**Refresh** looks for new ones) or the file (**Choose…**).
3. Turn on the switch at the top of that card (it says **Off**, then **Reading**). The video appears on the left.
4. Under **Numbers**, click the first number (**Home score**).
5. On the video, drag a box around the home score's digits. Make the box cover every digit the number can have (both digits of a score, even while it's still a single digit), with a little room around them.
6. Do the same for each number in the list. Numbers your scoreboard doesn't have can stay without a box.

Each box is labeled with its number and what the reader sees in it. Under **Numbers**, each number shows what it read and what went on air: *reads "42" → 42*. Drag a box to move it, or drag its corner to resize it. **Remove box** (below the list, with the number selected) removes it.

The numbers to box depend on the sport you picked on the Game tab:

| Sport | Numbers |
| --- | --- |
| Basketball | Home score, Away score, Game clock, Period, Shot clock, Home fouls, Away fouls |
| Football | Home score, Away score, Game clock, Quarter, Down, To go, Ball on, Play clock, Home timeouts, Away timeouts |
| Baseball and softball | Home runs, Away runs, Inning, Balls, Strikes, Outs |

## Kinds of digits

With a number selected, its box has two settings:

- **Digits**:
  - **Seven-segment** for the usual scoreboard digits made of seven bars (LED or light bulbs, red, amber or white). The reader checks which bars are lit, which is quick and reliable.
  - **Printed or matrix** for anything else: digits made of dots (an LED matrix), a video board, or printed numbers. These use the computer's built-in text recognition (Apple's on a Mac, and Windows' own on a PC).
- **Lean**: many scoreboards' digits slant a little. The reader measures the slant when you draw a box; **Detect** measures it again (after you move the box, say).

## Fine-tuning the picture

The reader sets itself up for most boards. When a number still misreads, the **Picture** card (on the right) cleans up the picture by hand before it's read. It's one set of settings for the whole board, and it applies to every seven-segment box.

Turn on **Show what the reader sees** above the video first. The whole picture turns black and white: white is what reads as lit, black is what doesn't. Each box is tinted in its number's color and shows exactly what that box reads. A clean box shows its digits in solid white with black gaps between them, and nothing lit between the digits.

- **High contrast** brings up dim strokes so they read as bold as the bright ones.
- **Invert colors** is for dark digits on a light face (LCD and printed boards). Leave it off for digits that light up on a dark face (LED and bulb boards).
- **Field auto invert** (on to start with) works out for each box whether its digits are light or dark, instead of using **Invert colors**.
- **Black level** and **White level** decide what's lit: lit starts halfway between them. Raise the black level to drop dim things to black (glow around lit LEDs, unlit segments, borders); lower the white level to bring dim digits up to white.
- **Italic correction** straightens slanted digits, on top of each box's **Lean**.
- **Pixel connectivity** joins dots and bulbs into solid strokes.
- **Erode** thins what's lit, which pulls apart digits that run together. **Dilate** thickens it, which joins up broken segments.

The levels start out **Automatic**: the reader works out where lit starts for each box, and leaves out the glow a camera can show around bright LEDs. While they're automatic, the two level sliders show where it's cutting. Moving either one sets the levels by hand, starting from there, so the picture doesn't jump; from then on, the levels cut exactly where they're set. **Back to automatic** puts every picture setting back the way it started.

Changes apply straight away, without interrupting the video.

## How a reading goes on air

The reader doesn't trust a single look. A changed score, foul count, period, down or inning must read the same twice in a row before it goes on air, which filters out a misread from someone walking past the board. A clock counting down is different: it goes on air at once, because it changes every second, but a jump in the clock (or a misread) has to read the same twice too.

While a change is waiting, the list says *(checking …)*.

**Readings a second** (on the right) is how often it looks. At 30, the most, it reads every frame of most cameras: a running clock goes on air as it changes, and a new score a frame later, once it has read the same twice. Lower it on an older computer. Boxes set to **Printed or matrix** are read up to 10 times a second, since text recognition takes longer.

## Readings and buttons together

On the **Game** tab, **Where the numbers come from** lists every number, with a green light when it's coming from the scoreboard. Each number can be:

- **Auto**: the scoreboard's reading when there is one, and the buttons otherwise. If the reader stops seeing a number (someone's standing in front of the camera), the last good number stays on air.
- **Buttons**: the buttons only, whatever the board says. Use it for a number your board doesn't have or the reader keeps getting wrong.

You can use both: let the reader do the score and the clock while you click the fouls in by hand.

## ScoreSight or a data feed

If ScoreSight (or another program) is already reading the scoreboard, pick **ScoreSight or data feed** under **From**:

1. **Address**: where the numbers are published. ScoreSight's is `http://127.0.0.1:18099/xml`. Any XML or JSON feed works.
2. Below it, type the name each number has in the feed (ScoreSight uses the names you gave its boxes).

Readings ScoreSight marks as failed are skipped.

## Tips

- **Set up before the game** with a video of the board: record a minute of the scoreboard with the camera, pick **Video file**, and draw the boxes on that.
- **Check the readings during warmups**, when the clock is running and the scores are being tested.
- **Draw boxes snugly**: around the digits with a little margin, not around the whole panel with its labels.
- If a number keeps misreading, try the other **Digits** setting, or press **Detect** again. Then turn on **Show what the reader sees** and try the **Picture** settings (see [Fine-tuning the picture](#fine-tuning-the-picture)).
- If the board's LEDs glow on camera, turn the camera's exposure (or iris) down a little: the digits get crisper and read more reliably.
- Moved the camera? Move the boxes to match (drag them on the video).

Next: [Designing graphics](06-designing-graphics.md).
